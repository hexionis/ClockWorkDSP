// Defines the sound language. Runs before the user's module and receives the
// native functions, which validate everything again on the Rust side.
// runtime.rs evaluates this file as an expression, so no global is added.
function install(native) {
  "use strict";
  const { entries, getPrototypeOf, freeze, prototype: plain } = Object;
  const { isArray } = Array;

  class Env {
    #id;
    constructor(id) { this.#id = id; }
    static id(v) { return typeof v === "object" && v !== null && #id in v ? v.#id : -1; }
  }

  class Signal {
    #id;
    constructor(id) { this.#id = id; }
    static id(v) { return typeof v === "object" && v !== null && #id in v ? v.#id : -1; }
    filter(options) { return new this.constructor(native.filter(this.#id, pack("filter", options))); }
    gain(amount) { return new this.constructor(native.gain(this.#id, [describe("amount", amount)])); }
    echo(options) { return new this.constructor(native.echo(this.#id, pack("echo", options))); }
  }

  class Scene extends Signal {}

  class Placed {
    constructor(time, id) { this.time = time; this.id = id; freeze(this); }
  }

  const typeName = (v) => {
    if (v === undefined) return "undefined";
    if (v === null) return "null";
    if (isArray(v)) return "dizi";
    if (Env.id(v) >= 0) return "env";
    if (v instanceof Scene) return "sahne";
    if (Signal.id(v) >= 0) return "sinyal";
    if (v instanceof Placed) return "at(...)";
    return { number: "sayı", string: "metin", boolean: "boolean", function: "işlev" }[typeof v] ?? "nesne";
  };

  // [name, kind, value]
  const describe = (name, v) => {
    if (typeof v === "number") return [name, "number", v];
    if (typeof v === "string") return [name, "text", v];
    if (v === undefined) return [name, "missing", 0];
    if (Env.id(v) >= 0) return [name, "env", Env.id(v)];
    return [name, "other", typeName(v)];
  };

  const pack = (block, options) => {
    if (options === undefined) return [];
    if (typeof options !== "object" || options === null || getPrototypeOf(options) !== plain) {
      native.fail(`${block} parametreleri { ad: değer } biçiminde beklenir, ${typeName(options)} verildi`);
    }
    return entries(options).map(([name, value]) => describe(name, value));
  };

  const signalId = (block, v) => {
    if (v instanceof Scene || Signal.id(v) < 0) {
      native.fail(`${block} bir sinyal bekler, ${typeName(v)} verildi`);
    }
    return Signal.id(v);
  };

  globalThis.osc = (options) => new Signal(native.osc(pack("osc", options)));
  globalThis.noise = (options) => new Signal(native.noise(pack("noise", options)));
  globalThis.env = (points, options) => new Env(native.env(points, pack("env", options)));
  globalThis.layer = (...signals) =>
    new Signal(native.layer(signals.map((s) => signalId("layer", s))));
  globalThis.at = (time, signal) => {
    native.at([describe("time", time)]);
    return new Placed(time, signalId("at", signal));
  };
  globalThis.scene = (items) => {
    if (!isArray(items)) {
      native.fail(`scene bir at(...) dizisi bekler, ${typeName(items)} verildi`);
    }
    const flat = [];
    for (const item of items) {
      if (!(item instanceof Placed)) {
        native.fail(`scene yalnızca at(saniye, sinyal) öğeleri alır, ${typeName(item)} verildi`);
      }
      flat.push(item.time, item.id);
    }
    return new Scene(native.scene(flat));
  };
  Math.random = () => native.random();

  // Id of an exported scene, or -1.
  return (value) => (value instanceof Scene ? Signal.id(value) : -1);
}
