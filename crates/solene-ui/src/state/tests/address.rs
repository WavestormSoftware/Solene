use super::*;

#[test]
fn url_search_and_bang_normalization() {
    let mut config = Config::default();
    assert_eq!(normalize_address_input("", &config), "solene://newtab");
    assert_eq!(normalize_address_input("  ", &config), "solene://newtab");
    assert_eq!(
        normalize_address_input("example.com", &config),
        "https://example.com"
    );
    assert_eq!(
        normalize_address_input("localhost:3000", &config),
        "http://localhost:3000"
    );
    assert_eq!(
        normalize_address_input("https://example.com/path", &config),
        "https://example.com/path"
    );
    assert_eq!(
        normalize_address_input("solene://slow", &config),
        "solene://slow"
    );
    assert_eq!(
        normalize_address_input("about:blank", &config),
        "about:blank"
    );
    assert_eq!(
        normalize_address_input("rust browser", &config),
        "https://duckduckgo.com/?q=rust%20browser"
    );
    assert_eq!(
        normalize_address_input("a&b", &config),
        "https://duckduckgo.com/?q=a%26b"
    );
    assert_eq!(
        normalize_address_input("hello world.com", &config),
        "https://duckduckgo.com/?q=hello%20world.com"
    );

    assert_eq!(
        search_url(&config, "!w Rust"),
        "https://en.wikipedia.org/w/index.php?search=Rust"
    );
    assert_eq!(
        search_url(&config, "!wiki Web browser"),
        "https://en.wikipedia.org/w/index.php?search=Web%20browser"
    );
    assert_eq!(
        search_url(&config, "!gh rune"),
        "https://github.com/search?q=rune"
    );
    assert_eq!(
        search_url(&config, "!mdn grid"),
        "https://developer.mozilla.org/en-US/search?q=grid"
    );
    assert_eq!(
        search_url(&config, "!g solene"),
        "https://www.google.com/search?q=solene"
    );
    assert_eq!(
        search_url(&config, "!ddg web"),
        "https://duckduckgo.com/?q=web"
    );
    assert_eq!(
        search_url(&config, "!zzz keep"),
        "https://duckduckgo.com/?q=%21zzz%20keep"
    );

    config.search.bangs = false;
    assert_eq!(
        search_url(&config, "!w Rust"),
        "https://duckduckgo.com/?q=%21w%20Rust"
    );
    config.search.bangs = true;
    config.search.default = "Google".to_string();
    assert_eq!(
        search_url(&config, "rust browser"),
        "https://www.google.com/search?q=rust%20browser"
    );
    config.search.default = "kagi".to_string();
    assert_eq!(
        search_url(&config, "rust"),
        "https://kagi.com/search?q=rust"
    );
}

#[test]
fn hosts_titles_and_address_display() {
    assert_eq!(
        host_of_url("https://user@en.wikipedia.org:8443/wiki?x=1#top"),
        "en.wikipedia.org:8443"
    );
    assert_eq!(host_of_url("https://example.com/"), "example.com");
    assert_eq!(host_of_url("http://localhost:8080/x"), "localhost:8080");
    assert_eq!(host_of_url("solene://newtab"), "");
    assert_eq!(host_of_url("about:blank"), "blank");
    assert_eq!(host_of_url("not a url"), "");

    assert!(is_new_tab_url(""));
    assert!(is_new_tab_url("solene://newtab"));
    assert!(!is_new_tab_url("https://example.com"));
    assert_eq!(fallback_title("solene://newtab"), "New Tab");
    assert_eq!(fallback_title("solene://error"), "Error");
    assert_eq!(fallback_title("solene://crash"), "Crashed");
    assert_eq!(fallback_title("solene://slow"), "Slow page");
    assert_eq!(fallback_title("solene://popup"), "Popup");
    assert_eq!(fallback_title("solene://unknown"), "solene://unknown");
    assert_eq!(fallback_title("https://example.com/a"), "example.com");
    assert_eq!(fallback_title("about:blank"), "blank");
}
