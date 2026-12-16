use vanta::browser::{
    ChromeLayout, FrameInput, LoadError, TabLabel, compose_frame, normalize_address,
};
use vanta::network::NetworkError;
use vanta::renderer::DrawCommand;

fn error_page_texts(error: &LoadError) -> Vec<String> {
    let layout = ChromeLayout::new(1024.0, 768.0, 1);
    let tabs = [TabLabel {
        title: "Error",
        active: true,
    }];
    let input = FrameInput {
        layout: &layout,
        tabs: &tabs,
        address: "https://example.com/",
        address_editing: false,
        loading: false,
        page: None,
        error: Some(error),
        status: "Load failed",
        status_error: false,
        hovered: None,
        pressed: None,
        can_back: false,
        can_forward: false,
    };
    let frame = compose_frame(&input);
    frame
        .commands
        .into_iter()
        .filter_map(|command| match command {
            DrawCommand::TextRun { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn error_page_shows_real_network_reason_not_generic_placeholder() {
    let trust_error = LoadError::Network {
        url: "https://example.com/".to_string(),
        error: NetworkError::TrustStore {
            message:
                "failed to load platform trust store: one or more certificates could not be parsed"
                    .to_string(),
        },
    };
    let texts = error_page_texts(&trust_error);
    let joined = texts.join(" ");
    assert!(
        joined.contains("trust store error"),
        "error page must show the typed trust-store reason, got: {joined}"
    );
    assert!(
        joined.contains("failed to load platform trust store"),
        "error page must show the detailed reason, got: {joined}"
    );
    assert!(
        !joined.contains("network loader initialization failed"),
        "generic placeholder must not replace the real reason: {joined}"
    );

    let dns_error = LoadError::Network {
        url: "https://missing.invalid/".to_string(),
        error: NetworkError::Dns {
            host: "missing.invalid".to_string(),
            message: "no such host".to_string(),
        },
    };
    let dns_texts = error_page_texts(&dns_error);
    let dns_joined = dns_texts.join(" ");
    assert!(
        dns_joined.contains("DNS lookup failed for 'missing.invalid'"),
        "DNS error page must show the real DNS reason, got: {dns_joined}"
    );
    assert!(
        dns_joined.contains("no such host"),
        "DNS error page must include the resolver message, got: {dns_joined}"
    );
}

#[test]
fn cli_accepts_gpu_selfcheck_flag() {
    let cli = vanta::app::parse_args(["--gpu-selfcheck"]).expect("parse args");
    assert!(cli.gpu_selfcheck);
    assert!(!cli.help);
    assert!(vanta::app::usage().contains("--gpu-selfcheck"));
}

#[test]
fn window_address_normalization_uses_same_url_parser_as_headless() {
    assert_eq!(
        normalize_address("https://example.com/path")
            .expect("https address")
            .as_string(),
        "https://example.com/path"
    );
    assert_eq!(
        normalize_address("example.com")
            .expect("bare host")
            .as_string(),
        "http://example.com/"
    );
    assert!(normalize_address("not a url").is_err());
}
