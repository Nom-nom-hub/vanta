use vanta_dom::{Attribute, AttributeNamespace, Namespace};

use crate::errors::ParseErrorCode;
use crate::token::{TagToken, Token, TokenKind};

use super::{BuildResult, TreeBuilder, is_html_whitespace};

const BREAKOUT_TAGS: &[&str] = &[
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "br",
    "center",
    "code",
    "dd",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "i",
    "img",
    "li",
    "listing",
    "menu",
    "meta",
    "nobr",
    "ol",
    "p",
    "pre",
    "ruby",
    "s",
    "small",
    "span",
    "strong",
    "strike",
    "sub",
    "sup",
    "table",
    "tt",
    "u",
    "ul",
    "var",
];

fn svg_tag_name(lower: &str) -> &str {
    match lower {
        "altglyph" => "altGlyph",
        "altglyphdef" => "altGlyphDef",
        "altglyphitem" => "altGlyphItem",
        "animatecolor" => "animateColor",
        "animatemotion" => "animateMotion",
        "animatetransform" => "animateTransform",
        "clippath" => "clipPath",
        "feblend" => "feBlend",
        "fecolormatrix" => "feColorMatrix",
        "fecomponenttransfer" => "feComponentTransfer",
        "fecomposite" => "feComposite",
        "feconvolvematrix" => "feConvolveMatrix",
        "fediffuselighting" => "feDiffuseLighting",
        "fedisplacementmap" => "feDisplacementMap",
        "fedistantlight" => "feDistantLight",
        "fedropshadow" => "feDropShadow",
        "feflood" => "feFlood",
        "fefunca" => "feFuncA",
        "fefuncb" => "feFuncB",
        "fefuncg" => "feFuncG",
        "fefuncr" => "feFuncR",
        "fegaussianblur" => "feGaussianBlur",
        "feimage" => "feImage",
        "femerge" => "feMerge",
        "femergenode" => "feMergeNode",
        "femorphology" => "feMorphology",
        "feoffset" => "feOffset",
        "fepointlight" => "fePointLight",
        "fespecularlighting" => "feSpecularLighting",
        "fespotlight" => "feSpotLight",
        "fetile" => "feTile",
        "feturbulence" => "feTurbulence",
        "foreignobject" => "foreignObject",
        "glyphref" => "glyphRef",
        "lineargradient" => "linearGradient",
        "radialgradient" => "radialGradient",
        "textpath" => "textPath",
        _ => lower,
    }
}

fn svg_attribute_name(lower: &str) -> &str {
    match lower {
        "attributename" => "attributeName",
        "attributetype" => "attributeType",
        "basefrequency" => "baseFrequency",
        "baseprofile" => "baseProfile",
        "calcmode" => "calcMode",
        "clippathunits" => "clipPathUnits",
        "diffuseconstant" => "diffuseConstant",
        "edgemode" => "edgeMode",
        "filterunits" => "filterUnits",
        "glyphref" => "glyphRef",
        "gradienttransform" => "gradientTransform",
        "gradientunits" => "gradientUnits",
        "kernelmatrix" => "kernelMatrix",
        "kernelunitlength" => "kernelUnitLength",
        "keypoints" => "keyPoints",
        "keysplines" => "keySplines",
        "keytimes" => "keyTimes",
        "lengthadjust" => "lengthAdjust",
        "limitingconeangle" => "limitingConeAngle",
        "markerheight" => "markerHeight",
        "markerunits" => "markerUnits",
        "markerwidth" => "markerWidth",
        "maskcontentunits" => "maskContentUnits",
        "maskunits" => "maskUnits",
        "numoctaves" => "numOctaves",
        "pathlength" => "pathLength",
        "patterncontentunits" => "patternContentUnits",
        "patterntransform" => "patternTransform",
        "patternunits" => "patternUnits",
        "pointsatx" => "pointsAtX",
        "pointsaty" => "pointsAtY",
        "pointsatz" => "pointsAtZ",
        "preservealpha" => "preserveAlpha",
        "preserveaspectratio" => "preserveAspectRatio",
        "primitiveunits" => "primitiveUnits",
        "refx" => "refX",
        "refy" => "refY",
        "repeatcount" => "repeatCount",
        "repeatdur" => "repeatDur",
        "requiredextensions" => "requiredExtensions",
        "requiredfeatures" => "requiredFeatures",
        "specularconstant" => "specularConstant",
        "specularexponent" => "specularExponent",
        "spreadmethod" => "spreadMethod",
        "startoffset" => "startOffset",
        "stddeviation" => "stdDeviation",
        "stitchtiles" => "stitchTiles",
        "surfacescale" => "surfaceScale",
        "systemlanguage" => "systemLanguage",
        "tablevalues" => "tableValues",
        "targetx" => "targetX",
        "targety" => "targetY",
        "textlength" => "textLength",
        "viewbox" => "viewBox",
        "viewtarget" => "viewTarget",
        "xchannelselector" => "xChannelSelector",
        "ychannelselector" => "yChannelSelector",
        "zoomandpan" => "zoomAndPan",
        _ => lower,
    }
}

fn foreign_namespaced_attribute(
    lower: &str,
) -> Option<(Option<&'static str>, &'static str, AttributeNamespace)> {
    match lower {
        "xlink:actuate" => Some((Some("xlink"), "actuate", AttributeNamespace::XLink)),
        "xlink:arcrole" => Some((Some("xlink"), "arcrole", AttributeNamespace::XLink)),
        "xlink:href" => Some((Some("xlink"), "href", AttributeNamespace::XLink)),
        "xlink:role" => Some((Some("xlink"), "role", AttributeNamespace::XLink)),
        "xlink:show" => Some((Some("xlink"), "show", AttributeNamespace::XLink)),
        "xlink:title" => Some((Some("xlink"), "title", AttributeNamespace::XLink)),
        "xlink:type" => Some((Some("xlink"), "type", AttributeNamespace::XLink)),
        "xml:lang" => Some((Some("xml"), "lang", AttributeNamespace::Xml)),
        "xml:space" => Some((Some("xml"), "space", AttributeNamespace::Xml)),
        "xmlns" => Some((None, "xmlns", AttributeNamespace::XmlNs)),
        "xmlns:xlink" => Some((Some("xmlns"), "xlink", AttributeNamespace::XmlNs)),
        _ => None,
    }
}

/// Adjusts foreign-content attribute names for MathML or SVG and applies the
/// standard XLink/XML/XMLNS attribute namespace adjustments.
pub(super) fn adjust_attributes(attributes: &[Attribute], namespace: Namespace) -> Vec<Attribute> {
    attributes
        .iter()
        .map(|attribute| {
            let lower = attribute.name();
            if matches!(namespace, Namespace::MathMl | Namespace::Svg)
                && let Some((prefix, local, attr_namespace)) = foreign_namespaced_attribute(lower)
            {
                return Attribute::namespaced(prefix, local, attr_namespace, attribute.value());
            }
            let adjusted = match namespace {
                Namespace::Html => lower,
                Namespace::MathMl => {
                    if lower == "definitionurl" {
                        "definitionURL"
                    } else {
                        lower
                    }
                }
                Namespace::Svg => svg_attribute_name(lower),
            };
            Attribute::new(adjusted, attribute.value())
        })
        .collect()
}

impl TreeBuilder {
    fn is_breakout_start_tag(&self, tag: &TagToken) -> bool {
        if BREAKOUT_TAGS.contains(&tag.name.as_str()) {
            return true;
        }
        tag.name == "font"
            && tag
                .attributes
                .iter()
                .any(|attr| matches!(attr.name(), "color" | "face" | "size"))
    }

    pub(super) fn process_foreign(&mut self, token: Token) -> BuildResult<Option<Token>> {
        match token.kind {
            TokenKind::Character(text) => {
                let mut out = String::with_capacity(text.len());
                let mut has_non_whitespace = false;
                for ch in text.chars() {
                    if ch == '\0' {
                        self.report_current(ParseErrorCode::UnexpectedNullCharacter);
                        out.push('\u{FFFD}');
                    } else {
                        if !is_html_whitespace(ch) {
                            has_non_whitespace = true;
                        }
                        out.push(ch);
                    }
                }
                if !out.is_empty() {
                    self.insert_text(&out)?;
                    if has_non_whitespace {
                        self.frameset_ok = false;
                    }
                }
                Ok(None)
            }
            TokenKind::Comment(data) => {
                self.insert_comment(data, None)?;
                Ok(None)
            }
            TokenKind::ProcessingInstruction(pi) => {
                self.insert_processing_instruction(pi.target, pi.data, None)?;
                Ok(None)
            }
            TokenKind::Doctype(_) => {
                self.report_current(ParseErrorCode::UnexpectedDoctype);
                Ok(None)
            }
            TokenKind::StartTag(tag) => {
                if self.is_breakout_start_tag(&tag) {
                    self.report_current(ParseErrorCode::UnexpectedTokenInForeignContent);
                    let target = self.open.iter().rev().copied().find(|id| {
                        self.is_html_namespace(*id)
                            || self.is_mathml_text_integration_point(*id)
                            || self.is_html_integration_point(*id)
                    });
                    if let Some(target) = target {
                        while self.current_node() != Some(target) {
                            if self.open.pop().is_none() {
                                break;
                            }
                        }
                    }
                    return self.dispatch_by_mode(Token {
                        kind: TokenKind::StartTag(tag),
                        span: self.current_span,
                    });
                }
                let Some(current) = self.adjusted_current_node() else {
                    return Ok(None);
                };
                let namespace = self.namespace_of(current).unwrap_or(Namespace::Html);
                let name = if namespace == Namespace::Svg {
                    svg_tag_name(&tag.name).to_string()
                } else {
                    tag.name.clone()
                };
                let attributes = adjust_attributes(&tag.attributes, namespace);
                self.insert_element(namespace, name, attributes, None)?;
                if tag.self_closing {
                    self.open.pop();
                }
                Ok(None)
            }
            TokenKind::EndTag(tag) => {
                if matches!(tag.name.as_str(), "br" | "p") {
                    self.report_current(ParseErrorCode::UnexpectedTokenInForeignContent);
                    let target = self.open.iter().rev().copied().find(|id| {
                        self.is_html_namespace(*id)
                            || self.is_mathml_text_integration_point(*id)
                            || self.is_html_integration_point(*id)
                    });
                    if let Some(target) = target {
                        while self.current_node() != Some(target) {
                            if self.open.pop().is_none() {
                                break;
                            }
                        }
                    }
                    return self.dispatch_by_mode(Token {
                        kind: TokenKind::EndTag(tag),
                        span: self.current_span,
                    });
                }
                self.foreign_end_tag(tag)
            }
            TokenKind::Eof => Ok(None),
        }
    }

    fn foreign_end_tag(&mut self, tag: TagToken) -> BuildResult<Option<Token>> {
        if tag.name == "script"
            && self
                .current_node()
                .is_some_and(|id| self.doc.is_element_named(id, Namespace::Svg, "script"))
        {
            self.open.pop();
            return Ok(None);
        }
        let Some(current) = self.current_node() else {
            return Ok(None);
        };
        let current_matches = self
            .doc
            .element(current)
            .is_some_and(|element| element.local_name().eq_ignore_ascii_case(&tag.name));
        if !current_matches {
            self.report_current(ParseErrorCode::UnexpectedTokenInForeignContent);
        }
        if self
            .doc
            .is_element_named(current, Namespace::Html, "template")
            && tag.name == "template"
        {
            return self.mode_in_head(Token {
                kind: TokenKind::EndTag(tag),
                span: self.current_span,
            });
        }

        let mut index = self.open.len() - 1;
        loop {
            if index == 0 {
                return Ok(None);
            }
            let node = self.open[index];
            let matches = self
                .doc
                .element(node)
                .is_some_and(|element| element.local_name().eq_ignore_ascii_case(&tag.name));
            if matches {
                while let Some(popped) = self.open.pop() {
                    if popped == node {
                        break;
                    }
                }
                return Ok(None);
            }
            index -= 1;
            let node = self.open[index];
            if !self.is_html_namespace(node) {
                continue;
            }
            if self.is_html(node, "template") && tag.name == "template" {
                return self.mode_in_head(Token {
                    kind: TokenKind::EndTag(tag),
                    span: self.current_span,
                });
            }
            return self.dispatch_by_mode(Token {
                kind: TokenKind::EndTag(tag),
                span: self.current_span,
            });
        }
    }
}
