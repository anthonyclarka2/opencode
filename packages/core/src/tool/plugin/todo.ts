export * as TodoTool from "./todo.js"

import { ToolFailure } from "@opencode/ai/effect"
import type { Context } from "@opencode/plugin/effect/plugin"
import { Effect, Schema } from "effect"
import { Flag } from "../../flag.js"
import { Permission } from "../../permission.js"
import { syncProcedure } from "../../plugin/scheme-host.js"
import DESCRIPTION from "../todowrite.txt"
import source from "./todo.scm" with { type: "text" }

export const name = "todowrite"

export const Info = Schema.Struct({
  content: Schema.String.annotate({ description: "Brief description of the task" }),
  status: Schema.Literals(["pending", "in_progress", "completed", "cancelled"]).annotate({
    description: "Current status of the task: pending, in_progress, completed, cancelled",
  }),
})
export type Info = typeof Info.Type

export const Input = Schema.Struct({
  todos: Schema.Array(Info).annotate({ description: "The updated todo list" }),
})

export const Output = Schema.Struct({
  todos: Schema.Array(Info),
})
export type Output = typeof Output.Type
const decodeResult = Schema.decodeUnknownSync(
  Schema.Struct({ output: Output, content: Schema.String, metadata: Output }),
)

export const summarize = (todos: ReadonlyArray<Info>) => {
  if (todos.length === 0) return "Todos cleared"
  const count = (status: Info["status"]) => todos.filter((todo) => todo.status === status).length
  const counts = [
    `${count("completed")}/${todos.length} completed`,
    ...(["in_progress", "pending", "cancelled"] as const).flatMap((status) =>
      count(status) ? [`${count(status)} ${status.replace("_", " ")}`] : [],
    ),
  ].join(", ")
  const active = todos.filter((todo) => todo.status === "in_progress").map((todo) => JSON.stringify(todo.content))
  return `Todos updated: ${counts}${active.length ? `. In progress: ${active.join(", ")}` : ""}`
}

export const Plugin = {
  id: "opencode.tool.todo",
  effect: Effect.fn("TodoTool.Plugin")(function* (ctx: Context) {
    const permission = yield* Permission.Service
    const flags = yield* Flag.Service
    const enabled = () => flags.current().todo.enabled
    const scheme = yield* Effect.cached(syncProcedure(source))
    const failure = (error: unknown) => new ToolFailure({ message: "Unable to update todos", error })

    yield* ctx.tool
      .transform((editor) => {
        if (!enabled()) return
        editor.add({
          name,
          options: { codemode: false },
          description: DESCRIPTION,
          input: Input,
          output: Output,
          execute: (input, context) =>
            Effect.gen(function* () {
              yield* permission
                .assert({
                  action: name,
                  resources: ["*"],
                  save: ["*"],
                  ...Permission.invocation(context),
                })
                .pipe(Effect.mapError(failure))
              if (!(yield* flags.enabled("scheme_todowrite"))) {
                return {
                  output: { todos: input.todos },
                  content: summarize(input.todos),
                  metadata: { todos: input.todos },
                }
              }
              const invoke = yield* scheme.pipe(Effect.mapError(failure))
              return yield* Effect.try({
                try: () => decodeResult(invoke(input.todos, JSON.stringify)),
                catch: failure,
              })
            }),
        })
      })
      .pipe(Effect.orDie)
  }),
}
