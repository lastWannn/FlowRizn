/* tslint:disable */
/* eslint-disable */

/**
 * A step-debugging session with breakpoints.
 */
export class WasmDebugger {
    free(): void;
    [Symbol.dispose](): void;
    answer(raw: string): string;
    continue_run(): string;
    current(): string;
    constructor(json: string);
    output(): string;
    step(): string;
    toggle_breakpoint(node_id: string): string;
    variables(): string;
}

/**
 * A resumable run session. Lives across JS calls; one per Run press.
 */
export class WasmRunner {
    free(): void;
    [Symbol.dispose](): void;
    constructor(json: string);
    output(): string;
    resume(raw: string): string;
    start(): string;
}

export function builtins_catalog(): string;

export function check_expr(text: string): string;

export function function_names(json: string): string;

export function generate_code(json: string, lang: string): string;

export function generate_code_with_lines(json: string, lang: string): string;

export function languages(): string;

export function normalise(json: string): string;

export function program_summary(json: string): string;

export function render_dot(json: string, raw_id: string): string;

export function render_dot_with_style(json: string, raw_id: string, style: string): string;

export function validate_program(json: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_wasmdebugger_free: (a: number, b: number) => void;
    readonly __wbg_wasmrunner_free: (a: number, b: number) => void;
    readonly builtins_catalog: () => [number, number];
    readonly check_expr: (a: number, b: number) => [number, number, number, number];
    readonly function_names: (a: number, b: number) => [number, number, number, number];
    readonly generate_code: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly generate_code_with_lines: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly languages: () => [number, number];
    readonly normalise: (a: number, b: number) => [number, number, number, number];
    readonly program_summary: (a: number, b: number) => [number, number, number, number];
    readonly render_dot: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly render_dot_with_style: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly validate_program: (a: number, b: number) => [number, number];
    readonly wasmdebugger_answer: (a: number, b: number, c: number) => [number, number];
    readonly wasmdebugger_continue_run: (a: number) => [number, number];
    readonly wasmdebugger_current: (a: number) => [number, number];
    readonly wasmdebugger_new: (a: number, b: number) => [number, number, number];
    readonly wasmdebugger_output: (a: number) => [number, number];
    readonly wasmdebugger_step: (a: number) => [number, number];
    readonly wasmdebugger_toggle_breakpoint: (a: number, b: number, c: number) => [number, number];
    readonly wasmdebugger_variables: (a: number) => [number, number];
    readonly wasmrunner_new: (a: number, b: number) => [number, number, number];
    readonly wasmrunner_output: (a: number) => [number, number];
    readonly wasmrunner_resume: (a: number, b: number, c: number) => [number, number];
    readonly wasmrunner_start: (a: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
