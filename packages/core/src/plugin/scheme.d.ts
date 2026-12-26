declare module "*.scm" {
  const source: string
  export default source
}

declare module "biwascheme" {
  class Interpreter {
    constructor(onError: (error: unknown) => never)
    evaluate(source: string): unknown
    invoke_closure(procedure: unknown, args: unknown[]): unknown
  }
  const BiwaScheme: {
    Interpreter: typeof Interpreter
    isClosure(value: unknown): boolean
  }
  export default BiwaScheme
}
