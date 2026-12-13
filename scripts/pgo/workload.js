// Southstar — the training workload for a profile-guided build: common JavaScript patterns run through southstar-jsshell.

var sink = 0;

function repeat(times, body) {
  for (var round = 0; round < times; round++) sink += body(round) | 0;
}

function Point(x, y) {
  this.x = x;
  this.y = y;
}
Point.prototype.add = function (other) {
  return new Point(this.x + other.x, this.y + other.y);
};
Point.prototype.norm = function () {
  return this.x * this.x + this.y * this.y;
};

class Shape {
  constructor(name) {
    this.name = name;
    this.sides = 0;
  }
  area() {
    return 0;
  }
  describe() {
    return this.name + ":" + this.area();
  }
}
class Rect extends Shape {
  constructor(w, h) {
    super("rect");
    this.w = w;
    this.h = h;
    this.sides = 4;
  }
  area() {
    return this.w * this.h;
  }
}
class Circle extends Shape {
  constructor(r) {
    super("circle");
    this.r = r;
  }
  area() {
    return Math.floor(3.14159 * this.r * this.r);
  }
}

repeat(60, function () {
  var p = new Point(0, 0);
  var step = new Point(1, 2);
  for (var i = 0; i < 20000; i++) p = p.add(step);
  return p.norm();
});

repeat(60, function () {
  var shapes = [];
  for (var i = 0; i < 5000; i++) shapes.push(i % 2 ? new Rect(i, 2) : new Circle(i % 9));
  var total = 0;
  for (var i = 0; i < shapes.length; i++) total += shapes[i].area() + shapes[i].describe().length;
  return total;
});

repeat(80, function () {
  var a = [];
  for (var i = 0; i < 20000; i++) a[i] = i * 3;
  var b = new Array(20000);
  for (var i = 0; i < 20000; i++) b[i] = a[i] + 1;
  var c = [];
  for (var i = 19999; i >= 0; i--) c[i] = b[i] - a[i];
  var total = 0;
  for (var i = 0; i < 20000; i++) total += a[i] + b[i] + c[i];
  while (a.length > 10000) a.pop();
  return total + a.length;
});

repeat(40, function (round) {
  var a = [];
  for (var i = 0; i < 8000; i++) a.push((i * 7919 + round) % 10007);
  var sorted = a.slice().sort(function (x, y) { return x - y; });
  var mapped = a.map(function (x) { return x * 2; }).filter(function (x) { return x % 3 === 0; });
  var sum = mapped.reduce(function (s, x) { return s + x; }, 0);
  var found = a.indexOf(sorted[100]) + a.includes(-1) + a.join(",").length;
  var spread = [...sorted.slice(0, 50), ...mapped.slice(0, 50)];
  for (const value of spread) sum += value;
  a.forEach(function (x) { sum += x & 1; });
  return sum + found + a.concat(sorted).length + sorted.reverse()[0];
});

repeat(60, function (round) {
  var words = [];
  for (var i = 0; i < 2000; i++) words.push("word" + ((i * 31 + round) % 500));
  var text = words.join(" ");
  var count = {};
  var parts = text.split(" ");
  for (var i = 0; i < parts.length; i++) count[parts[i]] = (count[parts[i]] || 0) + 1;
  var total = 0;
  for (var key in count) total += count[key] + key.length;
  total += text.toUpperCase().indexOf("WORD42") + text.replace(/word(\d)/g, "w$1").length;
  total += text.split(/\s+/).length + (text.match(/\d+/g) || []).length;
  total += text.substring(10, 500).trim().charCodeAt(5) + text.slice(-20).padStart(30, "*").length;
  total += `${round}:${total}`.length + text.startsWith("word") + text.lastIndexOf("9");
  var built = "";
  for (var i = 0; i < 3000; i++) built += String.fromCharCode(97 + (i % 26));
  return total + built.length + /^[a-z]+$/.test(built);
});

repeat(40, function (round) {
  var data = { items: [], meta: { round: round, tags: ["a", "b", "c"], nested: { ok: true, n: null } } };
  for (var i = 0; i < 1500; i++) data.items.push({ id: i, name: "item" + i, price: i * 1.5, on: i % 2 === 0 });
  var json = JSON.stringify(data);
  var back = JSON.parse(json);
  var total = 0;
  for (var i = 0; i < back.items.length; i++) total += back.items[i].price + back.items[i].name.length;
  var copy = Object.assign({}, back.meta, { extra: 1 });
  var { tags, ...rest } = copy;
  return total + json.length + Object.keys(rest).length + tags.length + Object.entries(back.meta).length;
});

repeat(60, function (round) {
  var map = new Map();
  var set = new Set();
  for (var i = 0; i < 6000; i++) {
    map.set("k" + (i % 1500), i);
    set.add((i * 13 + round) % 2000);
  }
  var total = 0;
  for (var [key, value] of map) total += value + key.length;
  for (var item of set) total += item;
  var weak = new WeakMap();
  var holder = {};
  weak.set(holder, round);
  return total + map.size + set.size + weak.get(holder) + map.has("k7") + set.delete(5);
});

repeat(60, function (round) {
  function counter(start) {
    var count = start;
    return { next: function () { return ++count; }, peek: () => count };
  }
  var c = counter(round);
  var total = 0;
  for (var i = 0; i < 30000; i++) total += c.next();
  var add = function (a) { return function (b) { return a + b; }; };
  var add5 = add(5);
  for (var i = 0; i < 20000; i++) total += add5(i);
  function sum() { var s = 0; for (var i = 0; i < arguments.length; i++) s += arguments[i]; return s; }
  function forward() { return sum.apply(null, arguments); }
  for (var i = 0; i < 10000; i++) total += forward(i, 1, 2) + sum.call(null, i) + Math.max(i, 3);
  var bound = sum.bind(null, 1);
  var defaults = (a, b = 2, ...more) => a + b + more.length;
  for (var i = 0; i < 10000; i++) total += bound(i) + defaults(i) + defaults(i, 1, 2, 3);
  return total + c.peek();
});

repeat(60, function (round) {
  var total = 0;
  var x = 1.5;
  for (var i = 1; i < 40000; i++) {
    x = (x * 1.000001 + i / 7) % 1000;
    total += (i & 0xff) ^ (i >> 3) | (i << 1);
    total += Math.floor(x) + Math.sqrt(i) + Math.abs(i - 500) + (i % 7 === 0 ? 1 : 0);
  }
  var big = 1n;
  for (var i = 1n; i < 40n; i++) big *= i;
  return total + Number(big % 1000n) + parseInt("123", 10) + parseFloat("1.5") + (0.1 + 0.2).toFixed(2).length;
});

repeat(40, function (round) {
  var bytes = new Uint8Array(16384);
  var floats = new Float64Array(2048);
  for (var i = 0; i < bytes.length; i++) bytes[i] = (i * 31 + round) & 0xff;
  for (var i = 0; i < floats.length; i++) floats[i] = bytes[i] / 3;
  var view = new DataView(bytes.buffer);
  var total = 0;
  for (var i = 0; i < 4096; i += 4) total += view.getUint32(i, true) & 0xffff;
  var words = new Int32Array(bytes.buffer, 0, 1024);
  for (var i = 0; i < words.length; i++) total += words[i] & 7;
  return total + floats.reduce(function (s, v) { return s + v; }, 0) + bytes.subarray(10, 20).length;
});

repeat(60, function (round) {
  function* range(n) { for (var i = 0; i < n; i++) yield i; }
  var total = 0;
  for (var value of range(4000)) total += value;
  var iterable = { *[Symbol.iterator]() { yield 1; yield 2; yield 3; } };
  var [first, second = 9, ...others] = iterable;
  total += first + second + others.length;
  for (var i = 0; i < 2000; i++) {
    try {
      if (i % 50 === 0) throw new RangeError("r" + i);
      total += i;
    } catch (error) {
      total += error.message.length + (error instanceof RangeError);
    } finally {
      total++;
    }
  }
  var o = { a: 1, get b() { return this.a + 1; }, set c(v) { this.a = v; } };
  for (var i = 0; i < 5000; i++) { o.c = i; total += o.b + ("a" in o) + (o.missing === undefined) + typeof o.a.length; }
  var proxy = new Proxy({}, { get: function (t, k) { return k.length; } });
  for (var i = 0; i < 2000; i++) total += proxy.abc + Reflect.has(o, "a");
  return total;
});

repeat(40, function (round) {
  var source = "";
  for (var i = 0; i < 150; i++) {
    source += "function f" + i + "(a, b) { var t = a * " + i + " + b; if (t > 10) { t -= b; } return [t, {k: t}].length + t; }\n";
  }
  source += "var acc = 0; for (var i = 0; i < 150; i++) acc += f" + (round % 150) + "(i, 2); acc;";
  var made = new Function("x", "return x * 2 + " + round + ";");
  return (0, eval)(source) + made(21);
});

var retained = null;
repeat(12, function (round) {
  function insert(node, key) {
    if (node === null) return { key: key, left: null, right: null, payload: [key, "v" + key, { n: key }] };
    if (key < node.key) node.left = insert(node.left, key);
    else if (key > node.key) node.right = insert(node.right, key);
    else node.payload = [key, "w" + key, { n: round }];
    return node;
  }
  function height(node) {
    return node === null ? 0 : 1 + Math.max(height(node.left), height(node.right));
  }
  var seed = round * 7919 + 1;
  for (var i = 0; i < 60000; i++) {
    seed = (seed * 1103515245 + 12345) & 0x7fffffff;
    retained = insert(retained, seed % 40000);
    if (i % 4 === 0) sink += [seed, { a: seed, b: [seed] }, "t" + (seed & 1023)].length;
  }
  if (round % 4 === 3) retained = null;
  return height(retained);
});

repeat(40, function (round) {
  var lines = [];
  for (var i = 0; i < 400; i++) {
    lines.push("2026-12-" + (10 + (i % 18)) + " GET /path/item" + i + "?q=" + (i * round) + "&lang=en-US HTTP/1.1 user" + i + "@example.org #" + (i % 7 ? "ok" : "fail"));
  }
  var text = lines.join("\n");
  var total = 0;
  var date = /(\d{4})-(\d{2})-(\d{2})/g;
  var match;
  while ((match = date.exec(text)) !== null) total += match[3].length + match.index % 3;
  total += text.replace(/[aeiou]/g, "").length + text.replace(/(\w+)@(\w+)\.org/g, "$2:$1").length;
  total += text.replace(/item(\d+)/g, function (all, digits) { return digits.length; }).length;
  total += text.split(/\n/).length + text.split(/[?&=]/).length + (text.match(/^\S+ GET/gm) || []).length;
  for (var i = 0; i < lines.length; i++) {
    total += /fail$/.test(lines[i]) + lines[i].search(/HTTP\/1\.[01]/) + /(?<user>user\d+)@/u.exec(lines[i]).groups.user.length;
    total += /^(?:\d+-){2}\d+\s[A-Z]{3,4}\s/i.test(lines[i]) + (lines[i].match(/[A-Z][a-z]|\bq=\d*/) || [""])[0].length;
  }
  for (var found of text.matchAll(/lang=([a-z]{2})-([A-Z]{2})/g)) total += found[1].length;
  return total;
});

var done = 0;
function tick(n) {
  return new Promise(function (resolve) { resolve(n); }).then(function (v) { return v + 1; });
}
async function chain(rounds) {
  var total = 0;
  for (var i = 0; i < rounds; i++) total += await tick(i);
  var all = await Promise.all([tick(1), tick(2), tick(3)]);
  return total + all.length;
}
for (var i = 0; i < 40; i++) chain(3000).then(function (v) { done += v; });

repeat(30, function (round) {
  var date = new Date(2026, 0, 1 + (round % 28), 12, 30);
  var total = date.getTime() % 1000 + date.getDay() + date.toISOString().length;
  var symbol = Symbol("s");
  var o = { [symbol]: 1, ["k" + round]: 2 };
  total += Object.getOwnPropertySymbols(o).length + Object.keys(o).length;
  var frozen = Object.freeze({ a: 1 });
  total += Object.isFrozen(frozen) + Object.getPrototypeOf(o) === Object.prototype;
  var labels = [];
  for (var i = 0; i < 3000; i++) labels.push(i.toString(16) + String(i % 3) + (i * 0.5).toString());
  switch (round % 3) {
    case 0: total += labels.length; break;
    case 1: total += labels[5].length; break;
    default: total += 1;
  }
  return total + labels.join("").length;
});

print("pgo workload " + (sink !== sink ? "nan" : "ok"));
