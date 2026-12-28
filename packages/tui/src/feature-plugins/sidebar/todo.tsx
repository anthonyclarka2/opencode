import { Plugin } from "@opencode/plugin/tui"
import { createMemo, For, Show } from "solid-js"
import { TodoItem } from "../../component/todo-item"
import type { ResolvedTheme } from "@opencode/theme/tui"
import { sessionTodos, type Todo } from "../../util/todo"

export type TodoSidebarModel = {
  readonly title: string
  readonly disclosure?: "open" | "closed"
  readonly summary?: string
  readonly items: readonly Todo[]
}

export function SidebarTodo(props: { context: Plugin.Context; sessionID: string }) {
  const [view, updateView] = props.context.storage.store("view", { initial: { open: true } })
  const list = createMemo(() =>
    sessionTodos(
      props.context.data.session.message.list(props.sessionID),
      props.context.data.session.get(props.sessionID)?.revert?.messageID,
    ),
  )
  const remaining = createMemo(
    () => list().filter((item) => item.status === "pending" || item.status === "in_progress").length,
  )
  const presentation = createMemo((): TodoSidebarModel | undefined => {
    if (list().length === 0) return
    if (list().length <= 2) return { title: "Todo", items: list() }
    if (view.open) return { title: "Todo", disclosure: "open", items: list() }
    return { title: "Todo", disclosure: "closed", summary: `${remaining()} remaining`, items: [] }
  })

  return (
    <TodoSidebarView
      theme={props.context.theme}
      model={presentation()}
      onToggle={() => {
        void updateView((draft) => {
          draft.open = !draft.open
        }).catch((error) => console.error("Failed to persist todo sidebar state", error))
      }}
    />
  )
}

export function TodoSidebarView(props: {
  theme: ResolvedTheme
  model: TodoSidebarModel | undefined
  onToggle: () => void
}) {
  return (
    <Show when={props.model}>
      {(model) => (
        <box>
          <box flexDirection="row" gap={1} onMouseDown={() => model().disclosure && props.onToggle()}>
            <Show when={model().disclosure}>
              <text fg={props.theme.text.base}>{model().disclosure === "open" ? "▼" : "▶"}</text>
            </Show>
            <text fg={props.theme.text.base}>
              <b>{model().title}</b>
              <Show when={model().summary}>
                <span style={{ fg: props.theme.text.muted }}> ({model().summary})</span>
              </Show>
            </text>
          </box>
          <For each={model().items}>{(item) => <TodoItem theme={props.theme} todo={item} />}</For>
        </box>
      )}
    </Show>
  )
}

export default Plugin.define({
  id: "opencode.sidebar.todo",
  setup(context) {
    context.ui.slot({
      append: "sidebar.content",
      render: (props) => <SidebarTodo context={context} sessionID={props.sessionID} />,
    })
  },
})
