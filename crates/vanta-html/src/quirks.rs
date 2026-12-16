use vanta_dom::QuirksMode;

use crate::token::DoctypeToken;

const QUIRKS_PUBLIC_PREFIXES: &[&str] = &[
    "+//silmaril//dtd html pro v0r11 19970101//",
    "-//as//dtd html 3.0 aswedit + extensions//",
    "-//advasoft ltd//dtd html 3.0 aswedit + extensions//",
    "-//ietf//dtd html 2.0 level 1//",
    "-//ietf//dtd html 2.0 level 2//",
    "-//ietf//dtd html 2.0 strict level 1//",
    "-//ietf//dtd html 2.0 strict level 2//",
    "-//ietf//dtd html 2.0 strict//",
    "-//ietf//dtd html 2.0//",
    "-//ietf//dtd html 2.1e//",
    "-//ietf//dtd html 3.0//",
    "-//ietf//dtd html 3.2 final//",
    "-//ietf//dtd html 3.2//",
    "-//ietf//dtd html 3//",
    "-//ietf//dtd html level 0//",
    "-//ietf//dtd html level 1//",
    "-//ietf//dtd html level 2//",
    "-//ietf//dtd html level 3//",
    "-//ietf//dtd html strict level 0//",
    "-//ietf//dtd html strict level 1//",
    "-//ietf//dtd html strict level 2//",
    "-//ietf//dtd html strict level 3//",
    "-//ietf//dtd html strict//",
    "-//ietf//dtd html//",
    "-//metrius//dtd metrius presentational//",
    "-//microsoft//dtd internet explorer 2.0 html strict//",
    "-//microsoft//dtd internet explorer 2.0 html//",
    "-//microsoft//dtd internet explorer 2.0 tables//",
    "-//microsoft//dtd internet explorer 3.0 html strict//",
    "-//microsoft//dtd internet explorer 3.0 html//",
    "-//microsoft//dtd internet explorer 3.0 tables//",
    "-//netscape comm. corp.//dtd html//",
    "-//netscape comm. corp.//dtd strict html//",
    "-//o'reilly and associates//dtd html 2.0//",
    "-//o'reilly and associates//dtd html extended 1.0//",
    "-//o'reilly and associates//dtd html extended relaxed 1.0//",
    "-//sq//dtd html 2.0 hotmetal + extensions//",
    "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
    "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//",
    "-//spyglass//dtd html 2.0 extended//",
    "-//sun microsystems corp.//dtd hotjava html//",
    "-//sun microsystems corp.//dtd hotjava strict html//",
    "-//w3c//dtd html 3 1995-03-24//",
    "-//w3c//dtd html 3.2 draft//",
    "-//w3c//dtd html 3.2 final//",
    "-//w3c//dtd html 3.2//",
    "-//w3c//dtd html 3.2s draft//",
    "-//w3c//dtd html 4.0 frameset//",
    "-//w3c//dtd html 4.0 transitional//",
    "-//w3c//dtd html experimental 19960712//",
    "-//w3c//dtd html experimental 970421//",
    "-//w3c//dtd w3 html//",
    "-//w3o//dtd w3 html 3.0//",
    "-//webtechs//dtd mozilla html 2.0//",
    "-//webtechs//dtd mozilla html//",
];

const LIMITED_QUIRKS_PUBLIC_PREFIXES: &[&str] = &[
    "-//w3c//dtd xhtml 1.0 frameset//",
    "-//w3c//dtd xhtml 1.0 transitional//",
];

const LIMITED_QUIRKS_HTML4_PUBLIC_PREFIXES: &[&str] = &[
    "-//w3c//dtd html 4.01 frameset//",
    "-//w3c//dtd html 4.01 transitional//",
];

/// Computes the document quirks mode from a DOCTYPE token using the WHATWG
/// rules.
pub(crate) fn quirks_mode_for_doctype(token: &DoctypeToken) -> QuirksMode {
    if token.force_quirks {
        return QuirksMode::Quirks;
    }
    let name = token.name.as_deref().unwrap_or("");
    if !name.eq_ignore_ascii_case("html") {
        return QuirksMode::Quirks;
    }
    let public_id = token
        .public_id
        .as_deref()
        .map(|value| value.to_ascii_lowercase());
    let system_id = token
        .system_id
        .as_deref()
        .map(|value| value.to_ascii_lowercase());

    if let Some(public) = public_id.as_deref() {
        if matches!(
            public,
            "-//w3o//dtd w3 html strict 3.0//en//" | "-/w3c/dtd html 4.0 transitional/en" | "html"
        ) {
            return QuirksMode::Quirks;
        }
        if QUIRKS_PUBLIC_PREFIXES
            .iter()
            .any(|prefix| public.starts_with(prefix))
        {
            return QuirksMode::Quirks;
        }
        let system_missing_or_empty = system_id.as_deref().is_none_or(str::is_empty);
        if LIMITED_QUIRKS_HTML4_PUBLIC_PREFIXES
            .iter()
            .any(|prefix| public.starts_with(prefix))
        {
            return if system_missing_or_empty {
                QuirksMode::Quirks
            } else {
                QuirksMode::LimitedQuirks
            };
        }
        if LIMITED_QUIRKS_PUBLIC_PREFIXES
            .iter()
            .any(|prefix| public.starts_with(prefix))
        {
            return QuirksMode::LimitedQuirks;
        }
    }

    if let Some(system) = system_id.as_deref() {
        if system == "http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd" {
            return QuirksMode::Quirks;
        }
    }

    QuirksMode::NoQuirks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doctype(
        name: Option<&str>,
        public_id: Option<&str>,
        system_id: Option<&str>,
        force_quirks: bool,
    ) -> DoctypeToken {
        DoctypeToken {
            name: name.map(str::to_string),
            public_id: public_id.map(str::to_string),
            system_id: system_id.map(str::to_string),
            force_quirks,
        }
    }

    #[test]
    fn should_choose_no_quirks_when_doctype_is_html() {
        assert_eq!(
            quirks_mode_for_doctype(&doctype(Some("html"), None, None, false)),
            QuirksMode::NoQuirks
        );
    }

    #[test]
    fn should_choose_quirks_when_force_quirks_is_set() {
        assert_eq!(
            quirks_mode_for_doctype(&doctype(Some("html"), None, None, true)),
            QuirksMode::Quirks
        );
    }

    #[test]
    fn should_choose_quirks_when_name_is_missing_or_not_html() {
        assert_eq!(
            quirks_mode_for_doctype(&doctype(None, None, None, false)),
            QuirksMode::Quirks
        );
        assert_eq!(
            quirks_mode_for_doctype(&doctype(Some("svg"), None, None, false)),
            QuirksMode::Quirks
        );
    }

    #[test]
    fn should_choose_quirks_for_html_4_0_transitional_public_id_without_system_id() {
        let token = doctype(
            Some("html"),
            Some("-//W3C//DTD HTML 4.0 Transitional//EN"),
            None,
            false,
        );
        assert_eq!(quirks_mode_for_doctype(&token), QuirksMode::Quirks);
    }

    #[test]
    fn should_choose_limited_quirks_for_xhtml_1_0_transitional_public_id() {
        let token = doctype(
            Some("html"),
            Some("-//W3C//DTD XHTML 1.0 Transitional//EN"),
            Some("http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd"),
            false,
        );
        assert_eq!(quirks_mode_for_doctype(&token), QuirksMode::LimitedQuirks);
    }

    #[test]
    fn should_choose_limited_quirks_for_html_4_01_transitional_with_system_id() {
        let token = doctype(
            Some("html"),
            Some("-//W3C//DTD HTML 4.01 Transitional//EN"),
            Some("http://www.w3.org/TR/html4/loose.dtd"),
            false,
        );
        assert_eq!(quirks_mode_for_doctype(&token), QuirksMode::LimitedQuirks);
    }

    #[test]
    fn should_choose_quirks_when_html_4_01_transitional_has_no_system_id() {
        let token = doctype(
            Some("html"),
            Some("-//W3C//DTD HTML 4.01 Transitional//EN"),
            None,
            false,
        );
        assert_eq!(quirks_mode_for_doctype(&token), QuirksMode::Quirks);
    }

    #[test]
    fn should_choose_quirks_for_ibm_system_id() {
        let token = doctype(
            Some("html"),
            None,
            Some("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd"),
            false,
        );
        assert_eq!(quirks_mode_for_doctype(&token), QuirksMode::Quirks);
    }
}
