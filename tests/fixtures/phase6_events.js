console.log("sync-start");

setTimeout(function () {
  console.log("timeout-0");
  Promise.resolve().then(function () {
    console.log("timeout-micro");
  });
}, 0);

Promise.resolve(1)
  .then(function (value) {
    console.log("promise-" + value);
    return value + 1;
  })
  .then(function (value) {
    console.log("chain-" + value);
  });

queueMicrotask(function () {
  console.log("queued-microtask");
});

var cancelled = setTimeout(function () {
  console.log("never");
}, 0);
clearTimeout(cancelled);

setTimeout(function (a, b) {
  console.log("timeout-args-" + a + "-" + b);
}, 10, "x", 2);

Promise.reject(new Error("nope")).catch(function (err) {
  console.log("caught-" + err.message);
});

console.log("sync-end");
