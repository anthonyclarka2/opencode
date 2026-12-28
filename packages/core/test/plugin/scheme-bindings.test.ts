/// <reference path="../../src/plugin/scheme.d.ts" />

import { expect, test } from "bun:test"
import { Flag } from "@opencode/core/flag"
import { Model } from "@opencode/core/model"
import { Plugin } from "@opencode/core/plugin"
import { PluginHost } from "@opencode/core/plugin/host"
import { IdentityPlugin } from "@opencode/core/plugin/identity"
import { Provider } from "@opencode/core/provider"
import { Rpc } from "@opencode/core/rpc"
import BiwaScheme from "biwascheme"
import { Effect, Layer, Schema } from "effect"
import { generateBinding } from "../../script/generate-scheme-bindings"
import bindings from "../../src/plugin/identity-render.generated.scm" with { type: "text" }
import identity from "../../src/plugin/identity.scm" with { type: "text" }
import { testEffect } from "../lib/effect"
import { PluginTestLayer } from "./fixture"

test("the bundled Scheme renderer accepts an encoded model and constructs the encoded result", () => {
  const vm = new BiwaScheme.Interpreter((error) => {
    throw error
  })
  const setup = vm.evaluate(`(let ()\n${bindings}\n${identity}\n)`)
  const render = vm.invoke_closure(setup, [false])
  const token = {}
  let resume: unknown
  const request = (continuation: unknown) => {
    resume = continuation
    return token
  }
  expect(vm.invoke_closure(render, [request, { id: "模型", providerID: "é", variant: "省" }])).toBe(token)
  expect(vm.invoke_closure(resume, ["Model 🧪"])).toEqual({
    text: "# Your Model\n- Name: Model 🧪\n- Provider ID: é\n- Model ID: 模型",
  })
  const variant = vm.evaluate(`(let ()\n${bindings}\nrender-input-variant\n)`)
  for (const value of ["省", ""]) expect(vm.invoke_closure(variant, [{ variant: value }])).toBe(value)
  class InheritedVariant {
    get variant() {
      return "inherited"
    }
  }
  expect(vm.invoke_closure(variant, [new InheritedVariant()])).toBe(false)
})

test("the generated binding matches the live schema and uses a stable field order", () => {
  expect(generateBinding("render", IdentityPlugin.RenderRpc.methods.render)).toBe(bindings)
  const output = Schema.Struct({ text: Schema.String })
  expect(generateBinding("ordered", { input: Schema.Struct({ z: Schema.String, a: Schema.String }), output })).toBe(
    generateBinding("ordered", { input: Schema.Struct({ a: Schema.String, z: Schema.String }), output }),
  )
  expect(generateBinding("encoded", { input: Schema.Struct({ value: Schema.NumberFromString }), output })).toBe(
    generateBinding("encoded", { input: Schema.Struct({ value: Schema.String }), output }),
  )
})

test("the generator rejects unsupported encoded shapes", () => {
  const input = Schema.Struct({ id: Schema.String })
  const output = Schema.Struct({ text: Schema.String })
  expect(() => generateBinding("render", { input: Schema.Array(input), output })).toThrow("expected a closed record")
  expect(() => generateBinding("render", { input: Schema.Struct({ id: Schema.Number }), output })).toThrow(
    "render input field id",
  )
  expect(() =>
    generateBinding("render", { input, output: Schema.Struct({ text: Schema.optionalKey(Schema.String) }) }),
  ).toThrow("Unsupported optional field in render output")
})

test("the generator rejects native objects projected as JSON strings", () => {
  const record = Schema.Struct({ value: Schema.String })
  const date = new Date("2026-01-02T00:00:00.000Z")
  const nativeDate = Schema.Struct({ value: Schema.Date })
  expect(Schema.encodeSync(nativeDate)({ value: date }).value).toBe(date)
  expect(() => Schema.decodeUnknownSync(nativeDate)({ value: date.toISOString() })).toThrow()
  expect(() => generateBinding("render", { input: nativeDate, output: record })).toThrow("render input field value")
  expect(() => generateBinding("render", { input: record, output: nativeDate })).toThrow("render output field value")
})

test("the generator rejects native URL fields projected as JSON strings", () => {
  const record = Schema.Struct({ value: Schema.String })
  const url = Schema.Struct({ value: Schema.URL })
  expect(() => generateBinding("render", { input: record, output: url })).toThrow("render output field value")
})

const model = { providerID: "test", id: "meta/muse-spark-1.1" }
const name = "Música 模型 🧪"
const output = { text: `# Your Model\n- Name: ${name}\n- Provider ID: test\n- Model ID: ${model.id}` }
const missing = { ...model, id: "不存在" }

for (const scheme of [false, true]) {
  const flags = `${scheme ? "" : "-"}scheme_identity,scheme_identity_rpc`
  const it = testEffect(PluginTestLayer.pipe(Layer.provide(Layer.succeed(Flag.Overrides, flags))))
  it.effect(`preserves encoded unary identity fixtures with ${scheme ? "Scheme" : "TypeScript"}`, () =>
    Effect.gen(function* () {
      const catalog = yield* Provider.Service
      yield* catalog.transform((editor) => {
        editor.models.update(Provider.ID.make(model.providerID), Model.ID.make(model.id), (draft) => {
          draft.name = name
        })
      })
      const plugins = yield* Plugin.Service
      const host = yield* PluginHost.make(plugins, "test")
      expect(yield* Flag.enabled("scheme_identity")).toBe(scheme)
      yield* IdentityPlugin.Plugin.effect(host)
      const rpc = yield* Rpc.Service
      const render = (input: unknown) => rpc.call(IdentityPlugin.RenderRpc.id, "render", input)

      expect(yield* render(model)).toEqual(output)
      expect(yield* render({ ...model, variant: "省", extra: true })).toEqual(output)
      for (const data of [missing, { ...missing, variant: "省" }]) {
        expect(yield* Effect.flip(render({ ...data, extra: true }))).toEqual({
          type: "model_not_found",
          message: "Model not found",
          data,
        })
      }
      expect(yield* Effect.flip(render({ ...model, variant: 1 }))).toMatchObject({ type: "rpc.invalid_input" })
    }),
  )
}
