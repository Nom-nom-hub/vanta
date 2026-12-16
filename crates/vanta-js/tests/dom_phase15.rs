//! Phase 15 DOM mutation, event class, checkbox/radio, and document.write tests.

use vanta_js::Runtime;

fn run(html: &str, script: &str) -> Vec<String> {
    let parsed = vanta_html::parse_document(html);
    let mut doc = parsed.document;
    doc.set_url("https://example.test/page");
    let mut rt = Runtime::new();
    rt.set_step_limit(2_000_000);
    rt.run_script(&mut doc, script, "dom-phase15.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_mutate_clone_query_and_scroll_nodes() {
    let lines = run(
        "<!doctype html><html><body><div id='root'><p id='a' class='x'>one</p><span id='b'>two</span></div><section id='outer'><div id='inner'><em id='deep'>d</em></div></section></body></html>",
        r##"
        var root = document.getElementById("root");
        var a = document.getElementById("a");
        var b = document.getElementById("b");
        var made = document.createElement("strong");
        made.id = "made";
        made.textContent = "new";
        root.insertBefore(made, b);
        console.log(root.children.length, root.children[1].id, root.children[2].id);
        var replace = document.createElement("i");
        replace.id = "rep";
        replace.textContent = "R";
        root.replaceChild(replace, a);
        console.log(document.getElementById("a"), document.getElementById("rep").textContent, root.children.length);
        made.remove();
        console.log(document.getElementById("made"), root.children.length);
        var copy = root.cloneNode(true);
        console.log(copy.children.length, copy.id, copy.querySelector("#rep").textContent);
        var shallow = root.cloneNode(false);
        console.log(shallow.children.length, shallow.id);
        console.log(root.contains(document.getElementById("rep")), root.contains(b), document.body.contains(root));
        console.log(document.getElementById("rep").matches(".x"), document.getElementById("rep").matches("#root > i"));
        console.log(document.getElementById("deep").closest("#outer").id, document.getElementById("deep").closest("section").id, document.getElementById("deep").closest("article"));
        console.log(root.closest("#root").id, document.getElementById("deep").closest("body").id);
        document.getElementById("deep").scrollIntoView();
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "3 made b",
            "null R 3",
            "null 2",
            "2 root R",
            "0 root",
            "true true true",
            "false true",
            "outer outer null",
            "root ",
        ]
    );
}

#[test]
fn should_toggle_checkbox_and_radio_groups_on_click() {
    let lines = run(
        "<!doctype html><html><body><input id='c' type='checkbox'><input id='r1' type='radio' name='g' checked><input id='r2' type='radio' name='g'><input id='other' type='radio' name='h' checked></body></html>",
        r##"
        var c = document.getElementById("c");
        var r1 = document.getElementById("r1");
        var r2 = document.getElementById("r2");
        var other = document.getElementById("other");
        var events = 0;
        c.addEventListener("change", function () { events = events + 1; });
        console.log(c.checked, r1.checked, r2.checked);
        c.click();
        console.log(c.checked, events);
        c.click();
        console.log(c.checked, events);
        r2.click();
        console.log(r1.checked, r2.checked, other.checked);
        r1.click();
        console.log(r1.checked, r2.checked, other.checked);
        r1.checked = true;
        console.log(r1.checked, r2.checked);
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "false true false",
            "true 1",
            "false 2",
            "false true true",
            "true false true",
            "true false",
        ]
    );
}

#[test]
fn should_expose_mouse_keyboard_event_and_document_write() {
    let lines = run(
        "<!doctype html><html><body><div id='box'>box</div></body></html>",
        r##"
        var box = document.getElementById("box");
        var m = new MouseEvent("click", { bubbles: true, cancelable: true, clientX: 12.5, clientY: 34, button: 1, buttons: 4, shiftKey: true, relatedTarget: box });
        console.log(m.type, m.bubbles, m.cancelable, m.clientX, m.clientY, m.button, m.buttons, m.shiftKey, m.relatedTarget === box);
        var seen = null;
        box.addEventListener("click", function (event) { seen = event; });
        box.dispatchEvent(m);
        console.log(seen.target === box, seen.clientX, seen.buttons);
        var k = new KeyboardEvent("keydown", { key: "a", code: "KeyA", ctrlKey: true, shiftKey: true, repeat: true, bubbles: true });
        console.log(k.type, k.key, k.code, k.ctrlKey, k.shiftKey, k.repeat);
        var keySeen = "";
        box.addEventListener("keydown", function (event) { keySeen = event.key + ":" + event.code + ":" + event.ctrlKey; });
        box.dispatchEvent(k);
        console.log(keySeen);
        var f = document.createElement("span");
        f.id = "written";
        f.textContent = "W";
        document.write("<p id='dw'>hello <b>bold</b></p>");
        document.writeln("<i>tail</i>");
        console.log(document.getElementById("dw").textContent, document.querySelector("b").textContent, document.querySelector("i").textContent);
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "click true true 12.5 34 1 4 true true",
            "true 12.5 4",
            "keydown a KeyA true true true",
            "a:KeyA:true",
            "hello bold bold tail",
        ]
    );
}
