/* tslint:disable */
/* eslint-disable */
export class TheseusEngine {
  free(): void;
  set_screen(mode: number): void;
  render_frame(dt_sec: number): void;
  upload_texture(name: string, img: HTMLImageElement): void;
  get_pod_anchors(): Float32Array;
  set_audio_energy(energy: number): void;
  set_selected_pod(idx: number): void;
  set_mouse_parallax(nx: number, ny: number): void;
  get_skin_accent_css(): string;
  constructor(canvas: HTMLCanvasElement, meshes_pack: Uint8Array, scene_json: string, materials_json: string);
  resize(width: number, height: number): void;
  set_crt(enabled: boolean, scanline: number, curvature: number, phosphor: number, vignette: number, bloom: number): void;
  set_skin(name: string): void;
}

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
  readonly memory: WebAssembly.Memory;
  readonly __wbg_theseusengine_free: (a: number, b: number) => void;
  readonly theseusengine_get_pod_anchors: (a: number) => [number, number];
  readonly theseusengine_get_skin_accent_css: (a: number) => [number, number];
  readonly theseusengine_new: (a: any, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number];
  readonly theseusengine_render_frame: (a: number, b: number) => void;
  readonly theseusengine_resize: (a: number, b: number, c: number) => [number, number];
  readonly theseusengine_set_audio_energy: (a: number, b: number) => void;
  readonly theseusengine_set_crt: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
  readonly theseusengine_set_mouse_parallax: (a: number, b: number, c: number) => void;
  readonly theseusengine_set_screen: (a: number, b: number) => void;
  readonly theseusengine_set_selected_pod: (a: number, b: number) => void;
  readonly theseusengine_set_skin: (a: number, b: number, c: number) => void;
  readonly theseusengine_upload_texture: (a: number, b: number, c: number, d: any) => [number, number];
  readonly __externref_table_alloc: () => number;
  readonly __wbindgen_export_1: WebAssembly.Table;
  readonly __wbindgen_exn_store: (a: number) => void;
  readonly __wbindgen_malloc: (a: number, b: number) => number;
  readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
  readonly __externref_table_dealloc: (a: number) => void;
  readonly __wbindgen_free: (a: number, b: number, c: number) => void;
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
