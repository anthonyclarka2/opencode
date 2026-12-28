/// <reference path="../../src/plugin/scheme.d.ts" />

import path from "path"
import { describe, expect, spyOn } from "bun:test"
import { Effect, Layer } from "effect"
import { Agent } from "@opencode/core/agent"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Flag } from "@opencode/core/flag"
import { PermissionPolicy } from "@opencode/core/permission/policy"
import { AbsolutePath } from "@opencode/core/schema"
import { Skill } from "@opencode/core/skill"
import { SkillInstructions } from "@opencode/core/skill/instructions"
import { it } from "../lib/effect"
import { readInitial, readUpdate } from "../lib/instructions"

const build = Agent.ID.make("build")
const effect = Skill.Info.make({
  id: Skill.ID.make("effect"),
  name: Skill.Name.make("Effect"),
  description: "Build applications with Effect",
  path: AbsolutePath.make(path.resolve("/skills/effect/SKILL.md")),
  content: "Effect guidance",
})
const hidden = Skill.Info.make({
  id: Skill.ID.make("hidden"),
  name: Skill.Name.make("Hidden"),
  path: AbsolutePath.make(path.resolve("/skills/hidden/SKILL.md")),
  content: "Undescribed guidance",
})
const denied = Skill.Info.make({
  id: Skill.ID.make("denied"),
  name: Skill.Name.make("Denied"),
  description: "Must not be advertised",
  path: AbsolutePath.make(path.resolve("/skills/denied/SKILL.md")),
  content: "Denied guidance",
})
const manual = Skill.Info.make({
  id: Skill.ID.make("manual"),
  name: Skill.Name.make("Manual"),
  description: "Load only when explicitly selected",
  autoinvoke: false,
  path: AbsolutePath.make(path.resolve("/skills/manual/SKILL.md")),
  content: "Manual guidance",
})

const makeLayer = (list: () => Skill.Info[], overrides?: string) =>
  AppNodeBuilder.build(SkillInstructions.node, [
    Skill.node.replace(Layer.mock(Skill.Service, { list: () => Effect.succeed(list()) })),
    Flag.node.replace(Flag.testLayer([], { overrides })),
  ])

describe.each([
  ["TypeScript", undefined],
  ["Scheme", "scheme_skill_instructions"],
] as const)("SkillInstructions (%s)", (_, overrides) => {
  const layer = (list: () => Skill.Info[]) => makeLayer(list, overrides)

  it.effect("renders described agent skills and updates the complete available list", () => {
    const agent = Agent.Info.make({
      ...Agent.Info.default(build),
      permissions: [{ action: "skill", resource: "denied", effect: "deny" }],
    })
    let skills = [hidden, denied, manual, effect]
    return Effect.gen(function* () {
      const instructions = yield* SkillInstructions.Service
      const initialized = yield* instructions
        .load(PermissionPolicy.fromRules(agent.permissions))
        .pipe(Effect.flatMap(readInitial))

      expect(initialized.text).toBe(
        [
          "Skills provide specialized instructions and workflows for specific tasks.",
          "Use the skill tool to load a skill when a task matches its description.",
          "The user may also invoke a skill directly. When that happens, its instructions appear in the conversation as a <skill_content> block, the same shape the skill tool returns. A skill that is already present this way does not need to be invoked again.",
          "<available_skills>",
          "  <skill>",
          "    <id>effect</id>",
          "    <name>Effect</name>",
          "    <description>Build applications with Effect</description>",
          "  </skill>",
          "</available_skills>",
        ].join("\n"),
      )
      expect(initialized.text).not.toContain("manual")

      skills = []
      expect(
        yield* instructions
          .load(PermissionPolicy.fromRules(agent.permissions))
          .pipe(Effect.flatMap((context) => readUpdate(context, initialized))),
      ).toMatchObject({ text: "Skill guidance is no longer available. Do not use any previously listed skill." })
    }).pipe(Effect.provide(layer(() => skills)))
  })

  it.effect("announces added and removed skills as deltas without restating the list", () => {
    const agent = Agent.Info.make(Agent.Info.default(build))
    const debugging = Skill.Info.make({
      id: Skill.ID.make("debugging"),
      name: Skill.Name.make("Debugging"),
      description: "Diagnose hard bugs",
      path: AbsolutePath.make(path.resolve("/skills/debugging/SKILL.md")),
      content: "Debugging guidance",
    })
    let skills = [effect]
    return Effect.gen(function* () {
      const instructions = yield* SkillInstructions.Service
      const initialized = yield* instructions
        .load(PermissionPolicy.fromRules(agent.permissions))
        .pipe(Effect.flatMap(readInitial))

      skills = [effect, debugging]
      const added = yield* instructions
        .load(PermissionPolicy.fromRules(agent.permissions))
        .pipe(Effect.flatMap((context) => readUpdate(context, initialized)))
      expect(added.text).toBe(
        [
          "New skills are available in addition to those previously listed:",
          "  <skill>",
          "    <id>debugging</id>",
          "    <name>Debugging</name>",
          "    <description>Diagnose hard bugs</description>",
          "  </skill>",
        ].join("\n"),
      )

      skills = [debugging]
      const removed = yield* instructions
        .load(PermissionPolicy.fromRules(agent.permissions))
        .pipe(Effect.flatMap((context) => readUpdate(context, added)))
      expect(removed.text).toBe("The following skill IDs are no longer available and must not be used: effect.")
    }).pipe(Effect.provide(layer(() => skills)))
  })

  it.effect("renders only the changed skill when a description changes", () => {
    const agent = Agent.Info.make(Agent.Info.default(build))
    let skills = [effect]
    return Effect.gen(function* () {
      const instructions = yield* SkillInstructions.Service
      const initialized = yield* instructions
        .load(PermissionPolicy.fromRules(agent.permissions))
        .pipe(Effect.flatMap(readInitial))

      skills = [Skill.Info.make({ ...effect, description: "Build applications with Effect v4" })]
      const changed = yield* instructions
        .load(PermissionPolicy.fromRules(agent.permissions))
        .pipe(Effect.flatMap((context) => readUpdate(context, initialized)))
      expect(changed.text).toBe(
        [
          "The following skills have changed. Each entry replaces the previously listed skill with the same ID:",
          "  <skill>",
          "    <id>effect</id>",
          "    <name>Effect</name>",
          "    <description>Build applications with Effect v4</description>",
          "  </skill>",
        ].join("\n"),
      )
    }).pipe(Effect.provide(layer(() => skills)))
  })

  it.effect("omits instructions when the selected agent denies all skills", () => {
    const agent = Agent.Info.make({
      ...Agent.Info.default(build),
      permissions: [{ action: "skill", resource: "*", effect: "deny" }],
    })
    return Effect.gen(function* () {
      const instructions = yield* SkillInstructions.Service
      expect(
        (yield* instructions.load(PermissionPolicy.fromRules(agent.permissions)).pipe(Effect.flatMap(readInitial)))
          .text,
      ).toBe("")
    }).pipe(Effect.provide(layer(() => [effect])))
  })

  it.effect("omits instructions when a resource-specific denial follows the global denial", () => {
    const agent = Agent.Info.make({
      ...Agent.Info.default(build),
      permissions: [
        { action: "skill", resource: "*", effect: "deny" },
        { action: "skill", resource: "hidden", effect: "deny" },
      ],
    })
    return Effect.gen(function* () {
      const instructions = yield* SkillInstructions.Service
      expect(
        (yield* instructions.load(PermissionPolicy.fromRules(agent.permissions)).pipe(Effect.flatMap(readInitial)))
          .text,
      ).toBe("")
    }).pipe(Effect.provide(layer(() => [effect])))
  })

  it.effect("retains specifically allowed skills after a global denial", () => {
    const agent = Agent.Info.make({
      ...Agent.Info.default(build),
      permissions: [
        { action: "skill", resource: "*", effect: "deny" },
        { action: "skill", resource: "effect", effect: "allow" },
      ],
    })
    return Effect.gen(function* () {
      const instructions = yield* SkillInstructions.Service
      expect(
        (yield* instructions.load(PermissionPolicy.fromRules(agent.permissions)).pipe(Effect.flatMap(readInitial)))
          .text,
      ).toContain("<name>Effect</name>")
    }).pipe(Effect.provide(layer(() => [effect])))
  })

  it.effect("omits instructions when a specifically allowed skill is denied again", () => {
    const agent = Agent.Info.make({
      ...Agent.Info.default(build),
      permissions: [
        { action: "skill", resource: "*", effect: "deny" },
        { action: "skill", resource: "effect", effect: "allow" },
        { action: "skill", resource: "effect", effect: "deny" },
      ],
    })
    return Effect.gen(function* () {
      const instructions = yield* SkillInstructions.Service
      expect(
        (yield* instructions.load(PermissionPolicy.fromRules(agent.permissions)).pipe(Effect.flatMap(readInitial)))
          .text,
      ).toBe("")
    }).pipe(Effect.provide(layer(() => [effect])))
  })
})

it.effect("interprets Scheme selection and rendering only with the explicit flag", () =>
  Effect.gen(function* () {
    const { default: BiwaScheme } = yield* Effect.promise(() => import("biwascheme"))
    using invoke = spyOn(BiwaScheme.Interpreter.prototype, "invoke_closure")
    const policy = PermissionPolicy.fromRules([{ action: "skill", resource: "denied", effect: "deny" }])
    const unicode = Skill.Info.make({
      ...effect,
      id: Skill.ID.make("étoile"),
      name: Skill.Name.make('"Echo" 森'),
      description: "line one\nline two 🌲",
    })
    const empty = Skill.Info.make({ ...effect, id: Skill.ID.make("z"), description: "", autoinvoke: true })
    const key = "core/skill-guidance"
    const run = (overrides?: string) => {
      let skills = [empty, unicode, manual, denied, hidden, effect]
      return Effect.gen(function* () {
        const service = yield* SkillInstructions.Service
        const instructions = yield* service.load(policy)
        const initial = yield* readInitial(instructions)
        const previous = initial.values[key]
        const expected = [
          { id: "effect", name: "Effect", description: "Build applications with Effect" },
          { id: "étoile", name: '"Echo" 森', description: "line one\nline two 🌲" },
          { id: "z", name: "Effect", description: "" },
        ]
        expect(previous).toEqual(expected)
        const reordered = expected.toReversed()
        const replacement = instructions[0]?.changed(reordered, previous)
        expect(replacement).toBe(
          `The available skills have changed. This list supersedes the previous available skills list.\n${initial.text}`,
        )

        skills = [empty, denied, Skill.Info.make({ ...unicode, description: "新しい説明" })]
        const delta = yield* service.load(policy).pipe(Effect.flatMap((source) => readUpdate(source, initial)))
        skills = [manual, hidden, denied]
        const removed = yield* service.load(policy).pipe(Effect.flatMap((source) => readUpdate(source, delta)))
        return { initial, replacement, delta, removed }
      }).pipe(Effect.provide(makeLayer(() => skills, overrides)))
    }

    const native = yield* run()
    expect(yield* run("all")).toEqual(native)
    expect(yield* run("all,-scheme_skill_instructions")).toEqual(native)
    expect(invoke).not.toHaveBeenCalled()
    expect(yield* run("scheme_skill_instructions")).toEqual(native)
    expect(invoke.mock.calls.map(([, args]) => args[0])).toEqual([
      "select",
      "initial",
      "initial",
      "select",
      "entries",
      "select",
      "removed",
    ])
  }),
)
