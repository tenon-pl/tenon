/** tenon.wasm: a URL, a path (Node), its bytes or a compiled module. */
export type WasmSource = URL | string | ArrayBuffer | ArrayBufferView | WebAssembly.Module;

/** The WebAssembly failed (a trap): a panic, with its message, or a stack overflow. */
export class TenonError extends Error {}

/** A call of a worker ended by `stop` or `terminate`. */
export class TenonStopped extends Error {}

/** What a block wrote, run in a new session after a setup (`session`). */
export interface SessionRun {
  /** What the setup wrote. */
  setup: string;
  /** Each item of the block: its lines (first, end not included, counted from 0) and what it wrote. */
  items: { lines: [number, number]; text: string }[];
}

/** Tenon in this thread. After a TenonError the next call starts a new instance; sessions open before it are gone. */
export interface Tenon {
  /** What `tenon FILE` writes for the program `text`: warnings, printed lines, then the value or the error. */
  run(text: string): string;
  /** The block `text` fed a line at a time to a new session after the lines of `setup`. */
  session(setup: string, text: string): SessionRun;
  /** A new session of `tenon repl`; several may be open at once. */
  repl(): Repl;
}

/** A session of `tenon repl`, fed a line at a time. */
export interface Repl {
  /** The prompt of the next line: "> ", or the continuation prompt inside an unfinished item. */
  readonly prompt: string;
  /** What `tenon repl` writes after the line `text` (without its line end). */
  line(text: string): string;
  /** Ends the session; a line after it is an error. */
  close(): void;
}

/** Tenon in a Web Worker (browser) or a worker thread (Node). */
export interface TenonWorker {
  run(text: string): Promise<string>;
  session(setup: string, text: string): Promise<SessionRun>;
  repl(): Promise<WorkerRepl>;
  /** Ends the worker at once: pending calls reject with TenonStopped, its sessions are gone, and a new worker starts for later calls. */
  stop(): void;
  /** Ends the worker for good: pending calls reject with TenonStopped, later calls are errors. */
  terminate(): void;
}

/** A session of `tenon repl` in a worker. */
export interface WorkerRepl {
  readonly prompt: string;
  line(text: string): Promise<string>;
  close(): Promise<void>;
}

/** Loads Tenon in this thread; by default tenon.wasm beside the module. */
export function load(source?: WasmSource): Promise<Tenon>;

/** Loads Tenon in a worker; by default tenon.wasm beside the module. */
export function loadWorker(source?: WasmSource): Promise<TenonWorker>;
