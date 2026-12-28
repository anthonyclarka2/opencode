import { syncProcedure } from "@opencode/core/plugin/scheme-host"
import { Effect, Schema } from "effect"
import type { Todo } from "../../../util/todo"
import source from "./todo.scm" with { type: "text" }

const model = Schema.decodeUnknownSync(
  Schema.Union([
    Schema.Literal(false),
    Schema.Struct({
      title: Schema.String,
      disclosure: Schema.optionalKey(Schema.Literals(["open", "closed"])),
      summary: Schema.optionalKey(Schema.String),
      items: Schema.Array(
        Schema.Struct({
          content: Schema.String,
          status: Schema.Literals(["pending", "in_progress", "completed", "cancelled"]),
        }),
      ),
    }),
  ]),
)
const bool = Schema.decodeUnknownSync(Schema.Boolean)

export async function loadSchemeTodo() {
  const invoke = await Effect.runPromise(syncProcedure(source))
  return {
    view: (todos: readonly Todo[], open: boolean) => model(invoke("view", todos, open)) || undefined,
    toggle: (count: number, open: boolean) => bool(invoke("toggle", count, open)),
  }
}
