import { expect, test } from "bun:test"
import { loadSchemeTodo } from "../../src/feature-plugins/system/storybook/scheme-todo"
import type { Todo } from "../../src/util/todo"

test("the Scheme sidebar controls disclosure and remaining todos", async () => {
  const sidebar = await loadSchemeTodo()
  const todos: Todo[] = [
    { content: "Review the plan", status: "completed" },
    { content: "Write 北京 fixtures", status: "in_progress" },
    { content: "Check the preview", status: "pending" },
    { content: "Remove the old UI", status: "cancelled" },
  ]
  expect(sidebar.view(todos, true)).toEqual({ title: "Todo", disclosure: "open", items: todos })
  const collapsed = sidebar.toggle(todos.length, true)
  expect(collapsed).toBe(false)
  expect(sidebar.view(todos, collapsed)).toEqual({
    title: "Todo",
    disclosure: "closed",
    summary: "2 remaining",
    items: [],
  })
  expect(sidebar.toggle(todos.length, collapsed)).toBe(true)
  expect(sidebar.toggle(2, true)).toBe(true)
  expect(sidebar.view(todos.slice(0, 2), false)).toEqual({ title: "Todo", items: todos.slice(0, 2) })
  expect(sidebar.view([], true)).toBeUndefined()
})
