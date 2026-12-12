// jsdom has no canvas: give every canvas a "no 2D context" answer instead of a noisy warning.
HTMLCanvasElement.prototype.getContext = (() => null) as unknown as HTMLCanvasElement["getContext"];
HTMLCanvasElement.prototype.toDataURL = () => "data:image/png;base64,";
(globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
