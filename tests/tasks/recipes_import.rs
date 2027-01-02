use regex::Regex;
use thor::tasks::recipes_import::{listing_urls, sitemap_urls, Robots};

#[test]
fn sitemap_urls_keeps_matching_locations() {
    let xml = "<urlset>
        <url><loc>https://site.test/recipes</loc></url>
        <url><loc> https://site.test/recipes/chili </loc><priority>1</priority></url>
        <url><loc>https://site.test/recipes/chili/print</loc></url>
    </urlset>";
    let pattern = Regex::new(r"^https://site\.test/recipes/[^/]+$").unwrap();

    assert_eq!(
        sitemap_urls(xml, &pattern),
        ["https://site.test/recipes/chili"]
    );
}

#[test]
fn listing_urls_keeps_the_first_of_each_link() {
    let html = r#"<a class="card" href="/b"></a><a class="card" href="/a"></a>
        <a href="/about"></a><a class="card" href="/b"></a>"#;
    let pattern = Regex::new(r#"<a class="card" href="([^"]+)""#).unwrap();

    assert_eq!(listing_urls(html, &pattern), ["/b", "/a"]);
}

#[test]
fn robots_matches_wildcards_and_anchors() {
    let robots = Robots::parse(
        "User-agent: other\nDisallow: /\n\n\
         User-agent: *\nDisallow: /search/* # results\nDisallow: /*.pdf$\nDisallow:\n",
        "thor-fitness",
    );

    assert!(!robots.allows("/search/chili"));
    assert!(!robots.allows("/files/menu.pdf"));
    assert!(robots.allows("/files/menu.pdf?page=1"));
    assert!(robots.allows("/recipes/search/"));
}

#[test]
fn robots_lets_the_longest_rule_decide() {
    let robots = Robots::parse(
        "User-agent: *\nDisallow: /recipes\nAllow: /recipes/public\nDisallow: /tie\nAllow: /tie\n",
        "thor-fitness",
    );

    assert!(!robots.allows("/recipes/private"));
    assert!(robots.allows("/recipes/public/chili"));
    assert!(robots.allows("/tie"));
}

#[test]
fn robots_prefers_the_group_for_this_client() {
    let text = "User-agent: *\nDisallow: /\n\n\
                User-agent: SomeBot\nUser-agent: Thor-Fitness\nDisallow: /private\n";

    let named = Robots::parse(text, "thor-fitness");
    assert!(named.allows("/recipes"));
    assert!(!named.allows("/private"));

    assert!(!Robots::parse(text, "another").allows("/recipes"));
}
