var app = document.getElementById("app");
var msg = document.querySelector("#msg");
msg.textContent = "Changed";
msg.setAttribute("data-state", "done");
msg.classList.add("highlight");
msg.classList.toggle("hidden", true);
msg.classList.replace("hidden", "active");
app.style.color = "red";
app.style.width = "200px";
app.style.backgroundColor = "rgb(1, 2, 3)";

var extra = document.createElement("span");
extra.id = "extra";
extra.className = "added";
extra.textContent = "From JS";
app.appendChild(extra);

var added = document.querySelectorAll("#app .added");
console.log("selector-count", added.length);
console.log("selector-first", added[0].id);

var clicks = 0;
var go = document.querySelector("#go");
go.addEventListener("click", function (event) {
  clicks += 1;
  console.log("click-handler", event.type, event.target.id, clicks, event.eventPhase);
  event.preventDefault();
});
go.addEventListener("click", function (event) {
  console.log("click-second", event.defaultPrevented);
});

var detached = document.createElement("div");
detached.setAttribute("data-x", "1");
console.log("attr", detached.getAttribute("data-x"), detached.hasAttribute("data-x"));
detached.removeAttribute("data-x");
console.log("attr-after", detached.getAttribute("data-x"));

document.body.setAttribute("data-ready", "yes");
document.title = "Updated";
console.log("dom-ready", document.title, msg.textContent, msg.className, msg.classList.contains("highlight"));
console.log("class-count", msg.classList.length, msg.classList.item(0));
console.log("body-ready", document.body.getAttribute("data-ready"));
console.log("doc-query", document.querySelectorAll("p.note").length);
