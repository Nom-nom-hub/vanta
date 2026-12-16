(function(){
  "use strict";

  // ---- hero pipeline animation ----
  var steps = [
    ["HTML","reading bytes into tokens"],
    ["DOM","building nodes and children"],
    ["CSS","turning text into rules"],
    ["Style","cascading and computing values"],
    ["Layout","placing boxes on the page"],
    ["Paint","drawing pixels with the GPU"]
  ];
  var nodes = document.querySelectorAll(".node");
  var stageName = document.getElementById("stageName");
  var stageDesc = document.getElementById("stageDesc");
  var pageMock = document.getElementById("pageMock");
  var step = 0;
  function tick(){
    for (var i = 0; i < nodes.length; i++){
      nodes[i].classList.toggle("on", i === step);
      nodes[i].classList.toggle("done", i < step);
    }
    stageName.textContent = steps[step][0];
    stageDesc.textContent = steps[step][1];
    pageMock.classList.toggle("lit", step >= 5);
    step = (step + 1) % (steps.length + 1);
  }
  tick();
  setInterval(tick, 1400);

  // ---- engine module info ----
  var mods = document.querySelectorAll(".mod");
  var info = document.getElementById("modInfo");
  mods.forEach(function(m){
    m.addEventListener("click", function(){
      mods.forEach(function(x){ x.classList.remove("sel"); });
      m.classList.add("sel");
      info.textContent = m.dataset.info;
      info.classList.add("on");
    });
  });

  // ---- live parser demo (small JS mirror of the parsing ideas) ----
  var input = document.getElementById("htmlInput");
  var out = document.getElementById("treeOut");
  var countEl = document.getElementById("nodeCount");
  var VOID = {area:1,base:1,br:1,col:1,embed:1,hr:1,img:1,input:1,link:1,meta:1,param:1,source:1,track:1,wbr:1};
  var RAW = {script:1,style:1};
  function decode(s){
    return s.replace(/&lt;/g,"<").replace(/&gt;/g,">").replace(/&quot;/g,'"').replace(/&#39;/g,"'").replace(/&amp;/g,"&");
  }
  function parse(src){
    var root = {type:"root", children:[]};
    var stack = [root];
    var i = 0, n = src.length;
    function cur(){ return stack[stack.length - 1]; }
    function pushText(t){
      if (!t) return;
      var c = cur();
      if (c.type === "text") { c.text += t; return; }
      c.children.push({type:"text", text:t});
    }
    while (i < n){
      var lt = src.indexOf("<", i);
      if (lt === -1){ pushText(decode(src.slice(i))); break; }
      if (lt > i) pushText(decode(src.slice(i, lt)));
      i = lt;
      if (src.slice(i, i+4) === "<!--"){
        var endC = src.indexOf("-->", i+4);
        if (endC === -1) endC = n;
        cur().children.push({type:"comment", text:src.slice(i+4, endC)});
        i = endC + 3; continue;
      }
      if (src[i+1] === "!" || src[i+1] === "?"){
        var gt = src.indexOf(">", i);
        if (gt === -1) gt = n;
        cur().children.push({type:"doctype", text:src.slice(i+2, gt).trim()});
        i = gt + 1; continue;
      }
      if (src[i+1] === "/"){
        var gt2 = src.indexOf(">", i);
        if (gt2 === -1) gt2 = n;
        var name = src.slice(i+2, gt2).trim().toLowerCase().split(/\s/)[0];
        for (var k = stack.length - 1; k > 0; k--){
          if (stack[k].name === name){ stack.length = k; break; }
        }
        i = gt2 + 1; continue;
      }
      var m = /^<([a-zA-Z][\w:-]*)/.exec(src.slice(i));
      if (!m){ pushText("<"); i++; continue; }
      var tag = m[1].toLowerCase();
      var j = i + m[0].length;
      var attrs = [];
      var selfClose = false;
      while (j < n){
        while (j < n && /\s/.test(src[j])) j++;
        if (src[j] === ">"){ j++; break; }
        if (src[j] === "/" && src[j+1] === ">"){ selfClose = true; j += 2; break; }
        var am = /^([^\s=\/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/.exec(src.slice(j));
        if (!am){ j++; continue; }
        var av = am[2] !== undefined ? am[2] : (am[3] !== undefined ? am[3] : (am[4] !== undefined ? am[4] : ""));
        attrs.push([am[1], decode(av)]);
        j += am[0].length;
      }
      var el = {type:"element", name:tag, attrs:attrs, children:[]};
      cur().children.push(el);
      i = j;
      if (RAW[tag] && !selfClose){
        var e = src.toLowerCase().indexOf("</" + tag, i);
        if (e === -1) e = n;
        el.children.push({type:"text", text:src.slice(i, e)});
        var egt = src.indexOf(">", e);
        i = egt === -1 ? n : egt + 1;
        continue;
      }
      if (!VOID[tag] && !selfClose) stack.push(el);
    }
    return root;
  }
  function esc(s){ return s.replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;"); }
  function render(node, depth, lines, counter){
    if (node.type === "root"){
      node.children.forEach(function(c){ render(c, depth, lines, counter); });
      return;
    }
    if (node.type === "element"){
      counter.count++;
      var a = node.attrs.map(function(p){ return ' <span class="attr">' + esc(p[0]) + '</span>=<span class="val">"' + esc(p[1]) + '"</span>'; }).join("");
      var self = VOID[node.name];
      lines.push('<div class="node-line" style="--d:' + depth + '"><span class="el">&lt;' + esc(node.name) + '</span>' + a + '<span class="el">' + (self ? "/&gt;" : "&gt;") + '</span></div>');
      if (!self){
        node.children.forEach(function(c){ render(c, depth + 1, lines, counter); });
        lines.push('<div class="node-line" style="--d:' + depth + '"><span class="el">&lt;/' + esc(node.name) + '&gt;</span></div>');
      }
      return;
    }
    if (node.type === "text"){
      var t = node.text.trim();
      if (!t) return;
      counter.count++;
      lines.push('<div class="node-line" style="--d:' + depth + '"><span class="txt">"' + esc(t.length > 120 ? t.slice(0,120) + "…" : t) + '"</span></div>');
      return;
    }
    if (node.type === "comment"){
      counter.count++;
      lines.push('<div class="node-line" style="--d:' + depth + '"><span class="cm">&lt;!-- ' + esc(node.text) + ' --&gt;</span></div>');
      return;
    }
    if (node.type === "doctype"){
      counter.count++;
      lines.push('<div class="node-line" style="--d:' + depth + '"><span class="cm">&lt;!DOCTYPE ' + esc(node.text) + '&gt;</span></div>');
    }
  }
  function update(){
    var src = input.value;
    if (src.length > 60000) src = src.slice(0, 60000);
    var lines = [], counter = { count: 0 };
    try {
      render(parse(src), 0, lines, counter);
    } catch (e){
      lines.push('<div class="node-line"><span class="cm">parse error: ' + esc(String(e.message || e)) + '</span></div>');
    }
    out.innerHTML = lines.join("");
    countEl.textContent = counter.count + (counter.count === 1 ? " node" : " nodes");
  }
  var pending = false;
  input.addEventListener("input", function(){
    if (pending) return;
    pending = true;
    requestAnimationFrame(function(){ pending = false; update(); });
  });
  update();

  // ---- reveal on scroll, counters, chart ----
  var io = new IntersectionObserver(function(entries){
    entries.forEach(function(en){
      if (!en.isIntersecting) return;
      en.target.classList.add("in");
      if (en.target.classList.contains("stats")){
        en.target.querySelectorAll("b[data-count]").forEach(function(b){
          var target = parseInt(b.dataset.count, 10);
          if (target === 0){ b.textContent = "0"; return; }
          var start = null;
          function anim(ts){
            if (!start) start = ts;
            var p = Math.min(1, (ts - start) / 1200);
            var eased = 1 - Math.pow(1 - p, 3);
            b.textContent = Math.round(target * eased).toLocaleString("en-US");
            if (p < 1) requestAnimationFrame(anim);
          }
          requestAnimationFrame(anim);
        });
      }
      io.unobserve(en.target);
    });
  }, { threshold: 0.2 });
  document.querySelectorAll(".cards3, .engine-grid, .demo-grid, .stats, .chart, .road, .cta h2").forEach(function(el){
    el.classList.add("reveal");
    io.observe(el);
  });
})();
