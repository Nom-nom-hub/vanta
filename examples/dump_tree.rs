use std::env;
use std::io::{self, Read};

use vanta::dom::{Document, Namespace, NodeData, NodeId};
use vanta::html::{
    FragmentContext, ParseOptions, parse_document_with_options, parse_fragment_with_options,
};

fn main() {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).expect("read stdin");
    let scripting = env::var("VANTA_SCRIPTING")
        .map(|v| v != "0")
        .unwrap_or(true);
    let options = ParseOptions {
        scripting_enabled: scripting,
        ..ParseOptions::default()
    };
    let mut output = String::new();
    if let Ok(label) = env::var("VANTA_FRAGMENT_CONTEXT") {
        let context = fragment_context_from_label(label.trim());
        let result = parse_fragment_with_options(&input, &context, options);
        for child in result.document.children(result.fragment) {
            dump(&result.document, child, 0, &mut output);
        }
    } else {
        let result = parse_document_with_options(&input, options);
        for child in result.document.children(result.document.root()) {
            dump(&result.document, child, 0, &mut output);
        }
    }
    print!("{output}");
}

fn fragment_context_from_label(label: &str) -> FragmentContext {
    let mut parts = label.splitn(2, ' ');
    let first = parts.next().unwrap_or_default();
    let rest = parts
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match (first, rest) {
        ("svg", Some(local)) => FragmentContext::new(Namespace::Svg, local),
        ("math", Some(local)) => FragmentContext::new(Namespace::MathMl, local),
        ("html", Some(local)) => FragmentContext::html(local),
        _ => FragmentContext::html(label),
    }
}

fn dump(doc: &Document, node: NodeId, depth: usize, out: &mut String) {
    let indent = format!("| {}{}", "  ".repeat(depth), "");
    let Some(current) = doc.node(node) else {
        return;
    };
    match current.data() {
        NodeData::Document => {}
        NodeData::DocumentFragment => {
            for child in doc.children(node) {
                dump(doc, child, depth, out);
            }
        }
        NodeData::Doctype(doctype) => {
            out.push_str(&indent);
            match (doctype.public_id(), doctype.system_id()) {
                (None, None) => out.push_str(&format!("<!DOCTYPE {}>\n", doctype.name())),
                (public, system) => out.push_str(&format!(
                    "<!DOCTYPE {} \"{}\" \"{}\">\n",
                    doctype.name(),
                    public.unwrap_or(""),
                    system.unwrap_or("")
                )),
            }
        }
        NodeData::Comment(data) => {
            out.push_str(&indent);
            out.push_str(&format!("<!-- {data} -->\n"));
        }
        NodeData::ProcessingInstruction(pi) => {
            out.push_str(&indent);
            out.push_str(&format!("<?{} {}?>\n", pi.target(), pi.data()));
        }
        NodeData::Text(data) => {
            out.push_str(&indent);
            out.push('"');
            out.push_str(data);
            out.push_str("\"\n");
        }
        NodeData::Element(element) => {
            out.push_str(&indent);
            match element.namespace() {
                Namespace::Html => out.push_str(&format!("<{}>\n", element.local_name())),
                Namespace::Svg => out.push_str(&format!("<svg {}>\n", element.local_name())),
                Namespace::MathMl => out.push_str(&format!("<math {}>\n", element.local_name())),
            }
            let mut attributes: Vec<(String, String)> = element
                .attributes()
                .iter()
                .map(|attribute| {
                    let name = match attribute.prefix() {
                        Some(prefix) => format!("{prefix} {}", attribute.name()),
                        None => attribute.name().to_string(),
                    };
                    (name, attribute.value().to_string())
                })
                .collect();
            attributes.sort_by(|left, right| left.0.cmp(&right.0));
            for (name, value) in attributes {
                out.push_str(&format!(
                    "| {}{}=\"{}\"\n",
                    "  ".repeat(depth + 1),
                    name,
                    value
                ));
            }
            if element.namespace() == Namespace::Html && element.local_name() == "template" {
                out.push_str(&format!("| {}content\n", "  ".repeat(depth + 1)));
                if let Some(contents) = element.template_contents() {
                    for child in doc.children(contents) {
                        dump(doc, child, depth + 2, out);
                    }
                }
            } else {
                for child in doc.children(node) {
                    dump(doc, child, depth + 1, out);
                }
            }
        }
    }
}
