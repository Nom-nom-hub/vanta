//! Phase 17 DOM, collection, convenience-method, FormData, and scroll tests.

use vanta_dom::Document;
use vanta_js::Runtime;

fn load(html: &str) -> (Document, Runtime) {
    let parsed = vanta_html::parse_document(html);
    let mut doc = parsed.document;
    doc.set_url("https://example.test/page");
    let mut rt = Runtime::new();
    rt.set_step_limit(2_000_000);
    (doc, rt)
}

fn run(html: &str, script: &str) -> Vec<String> {
    let (mut doc, mut rt) = load(html);
    rt.run_script(&mut doc, script, "dom-phase17.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_update_live_html_collections_and_node_lists_after_mutation() {
    let lines = run(
        "<!doctype html><html><body><div id='root'><p id='one' class='item'>1</p><p id='two' class='item'>2</p></div></body></html>",
        r##"
        var root = document.getElementById("root");
        var byClass = document.getElementsByClassName("item");
        var byTag = document.getElementsByTagName("p");
        var kids = root.children;
        var nodes = root.childNodes;
        console.log(byClass.length, byClass[0].id, byClass.item(1).id, byClass.namedItem("two").id);
        console.log(byTag.length, kids.length, nodes.length);
        var three = document.createElement("p");
        three.id = "three";
        three.className = "item";
        three.textContent = "3";
        root.appendChild(three);
        console.log(byClass.length, byClass[2].id, byTag.length, kids.length, nodes.length);
        var seen = "";
        for (var el of byClass) { seen += el.id + ","; }
        console.log(seen);
        var first = document.getElementById("one");
        root.removeChild(first);
        console.log(byClass.length, byClass[0].id, byClass.item(1).id, byClass.namedItem("one"));
        console.log(byTag.length, kids.length);
        var rootByClass = root.getElementsByClassName("item");
        console.log(rootByClass.length, root.getElementsByTagName("*").length);
        first.className = "item";
        root.appendChild(first);
        console.log(byClass.length, byClass[2].id);
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "2 one two two",
            "2 2 2",
            "3 three 3 3 3",
            "one,two,three,",
            "2 two three null",
            "2 2",
            "2 2",
            "3 one",
        ]
    );
}

#[test]
fn should_create_insert_and_split_around_document_fragments() {
    let lines = run(
        "<!doctype html><html><body><div id='root'><i id='mid'>mid</i></div></body></html>",
        r##"
        var root = document.getElementById("root");
        var frag = document.createDocumentFragment();
        var a = document.createElement("b");
        a.id = "a";
        a.textContent = "A";
        var b = document.createElement("b");
        b.id = "b";
        b.textContent = "B";
        frag.append(a, "text-", b);
        console.log(frag.nodeType, frag.children.length, frag.childNodes.length);
        root.appendChild(frag);
        console.log(root.children.length, root.textContent, frag.childNodes.length);
        var mid = document.getElementById("mid");
        var before = document.createElement("u");
        before.id = "before";
        before.textContent = "before";
        mid.before(before, "|");
        var after = document.createElement("u");
        after.id = "after";
        after.textContent = "after";
        mid.after(after, "|");
        console.log(root.textContent);
        var replacement = document.createElement("strong");
        replacement.id = "replaced";
        replacement.textContent = "R";
        mid.replaceWith("start-", replacement, "-end");
        console.log(root.textContent, root.children.length, document.getElementById("mid"));
        var prep = document.createElement("em");
        prep.id = "prep";
        prep.textContent = "P";
        root.prepend("first-", prep);
        console.log(root.firstChild.textContent, root.children[0].id, root.textContent);
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "11 2 3",
            "3 midAtext-B 0",
            "before|midafter|Atext-B",
            "before|start-R-endafter|Atext-B 5 null",
            "first- prep first-Pbefore|start-R-endafter|Atext-B",
        ]
    );
}

#[test]
fn should_support_class_list_toggle_force_and_replace() {
    let lines = run(
        "<!doctype html><html><body><div id='box' class='a b'></div></body></html>",
        r##"
        var box = document.getElementById("box");
        var list = box.classList;
        console.log(list.toggle("a", true), list.contains("a"), list.toggle("c", false), list.contains("c"));
        console.log(list.toggle("b"), list.contains("b"), list.toggle("d"), list.contains("d"));
        console.log(list.replace("a", "z"), list.value, list.replace("missing", "q"), list.value);
        console.log(box.className);
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "true true false false",
            "false false true true",
            "true z d false z d",
            "z d",
        ]
    );
}

#[test]
fn should_support_form_data_construction_mutation_iteration_and_controls() {
    let lines = run(
        "<!doctype html><html><body><form id='f'><input name='a' value='one'><input name='flag' type='checkbox' value='yes' checked><input name='flag' type='checkbox' value='no'><input name='missing' type='checkbox' value='no'><select name='s'><option value='x'>X</option><option value='y' selected>Y</option></select><textarea name='t'>hello</textarea><input name='disabled' value='bad' disabled></form></body></html>",
        r##"
        var fd = new FormData(document.getElementById("f"));
        console.log(fd.size, fd.get("a"), fd.get("flag"), fd.getAll("flag").length, fd.get("s"), fd.get("t"), fd.has("disabled"), fd.has("missing"));
        fd.append("a", "two");
        console.log(fd.size, fd.getAll("a").join(","), fd.get("a"));
        fd.set("a", "three");
        console.log(fd.size, fd.getAll("a").join(","), fd.get("a"));
        fd.append("empty", "");
        fd.delete("flag");
        console.log(fd.has("flag"), fd.size);
        var pairs = "";
        fd.forEach(function (value, name) { pairs += name + "=" + value + ";"; });
        console.log(pairs);
        var iterated = "";
        for (var entry of fd) { iterated += entry[0] + ":" + entry[1] + ";"; }
        console.log(iterated);
        var keys = "";
        for (var key of fd.keys()) { keys += key + ","; }
        var values = "";
        for (var value of fd.values()) { values += value + ","; }
        console.log(keys, values);
        var entries = "";
        for (var pair of fd.entries()) { entries += pair[0] + "=" + pair[1] + ";"; }
        console.log(entries);
        var empty = new FormData();
        empty.append("x", "1");
        console.log(empty.size, empty.get("x"), empty.get("nope"));
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "4 one yes 1 y hello false false",
            "5 one,two one",
            "4 three three",
            "false 4",
            "a=three;s=y;t=hello;empty=;",
            "a:three;s:y;t:hello;empty:;",
            "a,s,t,empty, three,y,hello,,",
            "a=three;s=y;t=hello;empty=;",
            "1 1 null",
        ]
    );
}

#[test]
fn should_queue_scroll_into_view_for_the_host_scroll_engine() {
    let (mut doc, mut rt) = load(
        "<!doctype html><html><body><div id='top'><span id='target'>target</span></div></body></html>",
    );
    rt.run_script(
        &mut doc,
        "document.getElementById('target').scrollIntoView({ block: 'center' });",
        "scroll.js",
    )
    .expect("script");
    let (node, block) = rt
        .take_pending_scroll_into_view(&doc)
        .expect("pending scroll request");
    let root = doc.document_element().expect("root");
    let target = doc
        .descendants(root)
        .find(|id| doc.get_attribute(*id, "id").ok().flatten().as_deref() == Some("target"))
        .expect("target node");
    assert_eq!(node, target);
    assert_eq!(block, "center");
    assert!(rt.take_pending_scroll_into_view(&doc).is_none());
}
