// Executed by the JavaScriptCore shell freshly compiled from pinned source.
class Box { constructor(value) { this.value = value; } }
const map = new Map([["a", new Box(10)], ["b", new Box(11)]]);
const values = new Uint8Array([...map.values()].map(v => v.value * 2));
let caught = 0;
try { throw new Error("fixture"); } catch (e) { if (e.message === "fixture") caught = 7; }
const result = {sum: values.reduce((a,b) => a+b, 0), caught, regexp: /^Hi5[A-Z]/.test("Hi5Browser")};
if (result.sum !== 42 || caught !== 7 || !result.regexp) throw Error("source fixture failed");
print("HI5_SOURCE_JSC="+JSON.stringify(result));
