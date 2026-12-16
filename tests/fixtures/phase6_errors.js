function levelThree() {
  throw new TypeError("bad value");
}

function levelTwo() {
  levelThree();
}

function levelOne() {
  try {
    levelTwo();
  } catch (err) {
    console.log("caught", err.name, err.message, err instanceof Error, err instanceof TypeError);
    console.log("stack-has-levelThree", String(err.stack).indexOf("levelThree") !== -1);
    console.log("stack-has-levelTwo", String(err.stack).indexOf("levelTwo") !== -1);
  }
}

levelOne();

setTimeout(function () {
  throw new Error("async failure");
}, 5);

console.log("after-timer-setup");
