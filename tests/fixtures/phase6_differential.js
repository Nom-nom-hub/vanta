var results = [];
results.push(1 + 2 * 3);
results.push("a" + 1 + 2);
results.push(1 + "2" * 3);
results.push(5 & 3);
results.push(-1 >>> 0);
results.push(2 ** 10);
results.push(null == undefined);
results.push(null === undefined);
results.push(typeof function () {});
results.push([3, 1, 2].slice().sort().join(","));
results.push([1, 2, 3, 4].map(function (v) { return v * v; }).join("|"));
results.push([1, 2, 3, 4].filter(function (v) { return v % 2 === 0; }).join("|"));
results.push([1, 2, 3, 4].reduce(function (a, b) { return a + b; }, 10));
results.push("  Hello ".trim().toUpperCase());
results.push("banana".slice(1, 4));
results.push("a,b,c".split(",").reverse().join("-"));
results.push("5".padStart(3, "0"));
results.push(parseInt("0xff", 16));
results.push(parseFloat("3.5x"));
results.push((1.234).toFixed(2));
results.push((255).toString(16));
results.push(JSON.stringify({ a: 1, b: [true, null, "s"] }));
results.push(JSON.stringify(JSON.parse('{"x":[1,2,3]}')));
results.push(Object.keys({ a: 1, b: 2, c: 3 }).join(","));
results.push(Math.max(1, 9, 4));
results.push(Math.sqrt(81));
results.push(Math.round(2.5));
var closureCount = (function () {
  var count = 0;
  return function () {
    count += 1;
    return count;
  };
})();
results.push(closureCount());
results.push(closureCount());
function Point(x, y) {
  this.x = x;
  this.y = y;
}
Point.prototype.sum = function () {
  return this.x + this.y;
};
var point = new Point(2, 3);
results.push(point.sum());
results.push(point instanceof Point);
var order = [];
for (var i = 0; i < 3; i += 1) {
  if (i === 1) continue;
  order.push(i);
}
results.push(order.join(","));
console.log(JSON.stringify(results));
