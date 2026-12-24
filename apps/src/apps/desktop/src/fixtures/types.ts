import type { ArgsOf, Method, ResultOf } from '../api'

// 묶음마다 `export default { ... } satisfies Handlers`
export type Handlers = { [M in Method]?: (args: ArgsOf<M>) => ResultOf<M> | Promise<ResultOf<M>> }

/** 고정 자료 오류 (RpcFailure 로 바뀐다) */
export class FixtureError extends Error {
  constructor(
    public code: string,
    message: string,
    public key?: string,
    public vars?: Record<string, string | number>,
  ) {
    super(message)
  }
}
