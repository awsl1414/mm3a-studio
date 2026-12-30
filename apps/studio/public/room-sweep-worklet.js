/**
 * AudioWorklet processor for low-latency raw mono PCM microphone capture during room log-sweep.
 * Served as a static self-origin module so strict Tauri CSP (`script-src 'self'`) is preserved
 * without relying on deprecated `ScriptProcessorNode` or `blob:` workers.
 */
class RoomSweepCaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this._active = true;
    this.port.onmessage = (event) => {
      if (event.data && event.data.type === 'stop') {
        this._active = false;
      }
    };
  }

  process(inputs) {
    if (!this._active) {
      return false;
    }
    const input = inputs[0];
    if (input && input.length > 0 && input[0] && input[0].length > 0) {
      const channel = input[0];
      const copy = new Float32Array(channel.length);
      copy.set(channel);
      this.port.postMessage(copy.buffer, [copy.buffer]);
    }
    return true;
  }
}

registerProcessor('room-sweep-capture-processor', RoomSweepCaptureProcessor);
