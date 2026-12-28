import { describe, expect, spyOn } from "bun:test"
import BiwaScheme from "biwascheme"
import { Effect, Stream } from "effect"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Flag } from "@opencode/core/flag"
import { Permission } from "@opencode/core/permission"
import { Session } from "@opencode/core/session"
import { Tool } from "@opencode/core/tool"
import { TodoTool } from "@opencode/core/tool/plugin/todo"
import { Document, Info, type Entry } from "@opencode/schema/config"
import { ConfigExperimental } from "@opencode/schema/config/experimental"
import { testEffect } from "./lib/effect"
import { permissionLayer } from "./lib/permission"
import { executeTool, registerToolPlugin, toolDefinitions, toolIdentity, toolNodeReplacements } from "./lib/tool"

const sessionID = Session.ID.make("ses_todo_tool_test")
const enabled = new ConfigExperimental.Info({ todo: true })
const todos = [
  { content: "Write tests", status: "in_progress" },
  { content: "Ship it", status: "pending" },
  { content: "Read the code", status: "completed" },
  { content: "Rewrite everything", status: "cancelled" },
] as const

const it = testEffect(AppNodeBuilder.build(Tool.node, toolNodeReplacements()))

const setup = (experimental: ConfigExperimental.Info | undefined, overrides?: string, denied = false) =>
  Effect.gen(function* () {
    yield* registerToolPlugin(TodoTool.Plugin, { event: { subscribe: () => Stream.never } }).pipe(
      Effect.provide(Flag.testLayer([document(experimental)], { overrides })),
      Effect.provide(
        permissionLayer({
          assert: (input) =>
            denied
              ? Effect.fail(
                  new Permission.BlockedError({ rules: [], permission: input.action, resources: input.resources }),
                )
              : Effect.void,
        }),
      ),
    )
    return yield* Tool.Service
  })

const names = (registry: Tool.Interface) =>
  toolDefinitions(registry).pipe(Effect.map((definitions) => definitions.map((definition) => definition.name)))

describe("TodoTool", () => {
  it.effect("is absent unless experimental.todo is enabled", () =>
    Effect.gen(function* () {
      expect(yield* names(yield* setup(undefined))).not.toContain(TodoTool.name)
      expect(yield* names(yield* setup(new ConfigExperimental.Info({ todo: false })))).not.toContain(TodoTool.name)
      expect(yield* names(yield* setup(undefined, "scheme_todowrite"))).not.toContain(TodoTool.name)
    }),
  )

  it.effect("registers todowrite on the native tool list and summarizes the update", () =>
    Effect.gen(function* () {
      const registry = yield* setup(enabled)
      const definition = (yield* toolDefinitions(registry)).find((tool) => tool.name === TodoTool.name)

      expect(definition?.inputSchema).toHaveProperty("properties.todos.type", "array")
      expect(definition?.inputSchema).toHaveProperty("properties.todos.items.required", ["content", "status"])
      expect(
        yield* executeTool(registry, {
          sessionID,
          ...toolIdentity,
          call: { type: "tool-call", id: "call-todo", name: TodoTool.name, input: { todos } },
        }),
      ).toEqual({
        status: "completed",
        output: { todos },
        content: [
          {
            type: "text",
            text: 'Todos updated: 1/4 completed, 1 in progress, 1 pending, 1 cancelled. In progress: "Write tests"',
          },
        ],
        metadata: { todos },
      })
    }),
  )

  it.effect("uses Scheme only on opt-in and after permission, with identical tool results", () =>
    Effect.gen(function* () {
      using invoke = spyOn(BiwaScheme.Interpreter.prototype, "invoke_closure")
      const fixture = [...todos, { content: '模型 "quoted"\n🧪', status: "in_progress" }] as const
      const run = (overrides?: string, denied?: boolean) =>
        Effect.gen(function* () {
          const registry = yield* setup(enabled, overrides, denied)
          return yield* Effect.forEach([fixture, []], (todos) =>
            executeTool(registry, {
              sessionID,
              ...toolIdentity,
              call: { type: "tool-call", id: "call-todo", name: TodoTool.name, input: { todos } },
            }),
          )
        }).pipe(Effect.scoped)
      const native = yield* run("all")
      expect(native[0]?.status).toBe("completed")
      expect(native[1]?.content).toEqual([{ type: "text", text: "Todos cleared" }])
      for (const result of yield* run("scheme_todowrite", true)) expect(result.status).toBe("error")
      expect(invoke).not.toHaveBeenCalled()
      expect(yield* run("scheme_todowrite")).toEqual(native)
      expect(invoke).toHaveBeenCalledTimes(2)
    }),
  )
})

function document(experimental: ConfigExperimental.Info | undefined): Entry {
  return new Document({ type: "document", info: new Info(experimental ? { experimental } : {}) })
}
