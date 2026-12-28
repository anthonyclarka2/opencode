/// <reference path="../plugin/scheme.d.ts" />

import { Effect, Schema } from "effect"
import { Skill } from "@opencode/schema/skill"
import { syncProcedure } from "../plugin/scheme-host.js"
import source from "./instructions.scm" with { type: "text" }

const selected = Schema.decodeUnknownSync(Schema.Array(Schema.Tuple([Skill.ID, Skill.Name, Schema.String])))
const lines = Schema.decodeUnknownSync(Schema.Array(Schema.String))
const text = Schema.decodeUnknownSync(Schema.String)

type Summary = { readonly id: Skill.ID; readonly name: Skill.Name; readonly description: string }

const rows = (skills: ReadonlyArray<Summary>) => skills.map((skill) => [skill.id, skill.name, skill.description])

export const schemeInstructions = Effect.gen(function* () {
  const invoke = yield* syncProcedure(source)
  return {
    select: (skills: ReadonlyArray<Skill.Info>) =>
      selected(
        invoke(
          "select",
          skills.map((skill) => [skill.id, skill.name, skill.description ?? false, skill.autoinvoke ?? true]),
          (left: string, right: string) => left.localeCompare(right) < 0,
        ),
      ).map(([id, name, description]) => ({ id, name, description })),
    entries: (skills: ReadonlyArray<Summary>) => lines(invoke("entries", rows(skills))),
    initial: (skills: ReadonlyArray<Summary>) => text(invoke("initial", rows(skills))),
    removed: () => text(invoke("removed", [])),
  }
})
