//! Phase 14 DOM API tests.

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
    rt.run_script(&mut doc, script, "dom-test.js")
        .unwrap_or_else(|error| panic!("script failed: {}", error.stack_string()));
    rt.console_entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect()
}

#[test]
fn should_support_inner_outer_html_insert_adjacent_and_siblings() {
    let lines = run(
        "<!doctype html><html><body><div id='root'><p id='a'>one</p><span id='b'>two</span></div></body></html>",
        r##"
        var root = document.getElementById("root");
        var a = document.getElementById("a");
        var b = document.getElementById("b");
        console.log(a.nextElementSibling.id, b.previousElementSibling.id);
        console.log(a.nextElementSibling.previousElementSibling.id);
        console.log(root.innerHTML);
        a.innerHTML = "<b>changed</b><i>!</i>";
        console.log(a.innerHTML, a.textContent);
        a.insertAdjacentHTML("beforebegin", "<em id='before'>B</em>");
        a.insertAdjacentHTML("afterend", "<em id='after'>A</em>");
        a.insertAdjacentHTML("afterbegin", "<u id='first'>F</u>");
        a.insertAdjacentHTML("beforeend", "<u id='last'>L</u>");
        console.log(root.children.length, root.children[0].id, root.children[1].id, root.children[2].id);
        console.log(a.firstChild.id, a.lastChild.id);
        b.outerHTML = "<strong id='replaced'>R</strong>";
        console.log(document.getElementById("replaced").textContent, document.getElementById("b"));
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "b a",
            "a",
            "<p id=\"a\">one</p><span id=\"b\">two</span>",
            "<b>changed</b><i>!</i> changed!",
            "4 before a after",
            "first last",
            "R null",
        ]
    );
}

#[test]
fn should_support_create_element_class_list_query_attributes_dataset_and_text() {
    let lines = run(
        "<!doctype html><html><body><div id='root' class='box' data-user-id='7' data-role='main'></div></body></html>",
        r##"
        var root = document.getElementById("root");
        console.log(root.classList.contains("box"), root.classList.length);
        root.classList.add("active", "wide");
        root.classList.remove("box");
        console.log(root.classList.contains("box"), root.classList.contains("active"), root.classList.toggle("wide"));
        console.log(root.getAttribute("data-user-id"), root.hasAttribute("data-role"));
        console.log(root.dataset.userId, root.dataset.role);
        root.dataset.userId = "9";
        root.dataset.newKey = "fresh";
        console.log(root.getAttribute("data-user-id"), root.getAttribute("data-new-key"));
        root.setAttribute("data-role", "changed");
        console.log(root.dataset.role);
        var child = document.createElement("section");
        child.id = "made";
        child.textContent = "hello";
        root.appendChild(child);
        console.log(root.querySelector("#made").textContent, root.querySelectorAll("section").length);
        root.removeChild(child);
        console.log(root.querySelector("#made"), root.children.length);
        console.log(root.attributes.length);
        "##,
    );
    assert_eq!(
        lines,
        vec![
            "true 1",
            "false true false",
            "7 true",
            "7 main",
            "9 fresh",
            "changed",
            "hello 1",
            "null 0",
            "5",
        ]
    );
}

#[test]
fn should_support_input_value_click_handler_and_form_submit() {
    let lines = run(
        "<!doctype html><html><body><form id='search'><input id='q' value='start'><button id='go' type='submit'>Go</button></form><button id='plain'>Plain</button></body></html>",
        r#"
        var q = document.getElementById("q");
        var go = document.getElementById("go");
        var form = document.getElementById("search");
        var plain = document.getElementById("plain");
        console.log(q.value, q.form.id, form.elements.length);
        q.value = "rust";
        console.log(q.value, q.getAttribute("value"));
        var clicked = 0;
        plain.onclick = function (event) { clicked = clicked + 1; event.preventDefault(); };
        plain.click();
        console.log("clicked", clicked);
        var submitted = 0;
        form.onsubmit = function (event) { submitted = submitted + 1; event.preventDefault(); };
        go.click();
        console.log("submitted", submitted);
        form.requestSubmit();
        console.log("submitted2", submitted);
        q.focus();
        console.log(document.activeElement.id);
        "#,
    );
    assert_eq!(
        lines,
        vec![
            "start search 2",
            "rust start",
            "clicked 1",
            "submitted 1",
            "submitted2 2",
            "q",
        ]
    );
}
