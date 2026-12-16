//! Fetches a URL over the network and prints status, bytes, and timing.
//!
//! Usage:
//!   `cargo run --example fetch_url -- https://example.com/`
//!   `cargo run --example fetch_url -- --page https://example.com/`
//!
//! `--page` uses the Phase 7 page loader (HTML parse, stylesheets, scripts).
//! TLS certificate verification is always enabled; there is no insecure flag.

use std::process::ExitCode;

use vanta::loader::PageLoader;
use vanta::network::Client;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut load_page = false;
    let mut url = None;
    for arg in args.by_ref() {
        if arg == "--page" {
            load_page = true;
        } else if url.is_none() {
            url = Some(arg);
        } else {
            eprintln!("usage: fetch_url [--page] <url>");
            return ExitCode::from(2);
        }
    }
    let Some(url) = url else {
        eprintln!("usage: fetch_url [--page] <url>");
        return ExitCode::from(2);
    };
    if load_page {
        run_page(&url)
    } else {
        run_fetch(&url)
    }
}

fn run_fetch(url: &str) -> ExitCode {
    let mut client = match Client::new() {
        Ok(client) => client,
        Err(error) => {
            eprintln!("client setup failed: {error}");
            return ExitCode::from(2);
        }
    };
    match client.get(url) {
        Ok(response) => {
            println!("status: {}", response.status);
            println!("final_url: {}", response.final_url.as_string());
            println!("bytes: {}", response.body.len());
            println!("redirects: {}", response.redirect_count);
            println!("cache: {:?}", response.cache_status);
            println!(
                "total_ms: {:.3}",
                response.timing.total.as_secs_f64() * 1000.0
            );
            println!("dns_ms: {:.3}", response.timing.dns.as_secs_f64() * 1000.0);
            println!(
                "connect_ms: {:.3}",
                response.timing.connect.as_secs_f64() * 1000.0
            );
            println!("tls_ms: {:.3}", response.timing.tls.as_secs_f64() * 1000.0);
            println!(
                "read_ms: {:.3}",
                response.timing.read.as_secs_f64() * 1000.0
            );
            println!(
                "write_ms: {:.3}",
                response.timing.write.as_secs_f64() * 1000.0
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("fetch failed ({}): {error}", error.class().as_str());
            ExitCode::from(1)
        }
    }
}

fn run_page(url: &str) -> ExitCode {
    let mut loader = match PageLoader::new() {
        Ok(loader) => loader,
        Err(error) => {
            eprintln!("loader setup failed: {error}");
            return ExitCode::from(2);
        }
    };
    match loader.load(url) {
        Ok(mut page) => {
            println!("status: {}", page.status);
            println!("final_url: {}", page.final_url.as_string());
            println!("document_bytes: {}", page.body_bytes);
            println!("total_ms: {:.3}", page.timing.total.as_secs_f64() * 1000.0);
            println!("title: {}", page.document.title());
            println!("stylesheets: {}", page.stylesheets.len());
            println!("scripts: {}", page.scripts.len());
            println!("html_diagnostics: {}", page.html_errors.len());
            println!("page_errors: {}", page.errors.len());
            for error in &page.errors {
                eprintln!("error: {error}");
            }
            for error in page.uncaught_errors() {
                eprintln!("uncaught: {}", error.stack_string());
            }
            let console = page.console_text();
            if !console.is_empty() {
                println!("console:");
                for line in console.lines() {
                    println!("  {line}");
                }
            }
            if let Err(error) = page.run_event_loop() {
                eprintln!("event loop error: {}", error.stack_string());
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("page load failed ({}): {error}", error.class().as_str());
            ExitCode::from(1)
        }
    }
}
