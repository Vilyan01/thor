use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::LazyLock,
    time::Duration,
};

use loco_rs::prelude::*;
use regex::Regex;
use reqwest::{Response, Url};

use crate::{
    data::settings::{NutritionSettings, RecipeSettings, RecipeSource},
    models::recipes::{self, Draft, Method},
};

const TIMEOUT: Duration = Duration::from_secs(60);

static LOC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<loc>\s*([^<]+?)\s*</loc>").expect("the pattern is valid"));

pub struct RecipesImport;
#[async_trait]
impl Task for RecipesImport {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "recipes:import".to_string(),
            detail: "Import slow-cooker and one-pot recipes from the sites in the config. Stored recipes are not fetched again.\nUsage:\ncargo loco task recipes:import\ncargo loco task recipes:import source:myplate".to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, vars: &task::Vars) -> Result<()> {
        let settings = NutritionSettings::from_config(&app_context.config)?;
        let sources = &settings.recipes.sources;
        let only = vars.cli_arg("source").ok();
        if let Some(key) = only {
            if !sources.iter().any(|source| source.key == *key) {
                let keys: Vec<&str> = sources.iter().map(|source| source.key.as_str()).collect();
                return Err(Error::string(&format!(
                    "unknown source: use {}",
                    keys.join(" or ")
                )));
            }
        }

        let mut crawler = Crawler::new(&settings)?;
        for source in sources {
            if only.is_none_or(|key| source.key == *key) {
                import(app_context, &mut crawler, &settings.recipes, source).await?;
            }
        }
        Ok(())
    }
}

async fn import(
    ctx: &AppContext,
    crawler: &mut Crawler,
    settings: &RecipeSettings,
    source: &RecipeSource,
) -> Result<()> {
    let key = &source.key;
    let found = discover(crawler, settings, source).await?;
    let stored = recipes::Model::known_urls(&ctx.db, key).await?;

    let mut known = 0;
    let mut imported = 0;
    let mut skipped: BTreeMap<&'static str, u32> = BTreeMap::new();
    for (url, method) in &found {
        if stored.contains(url) {
            known += 1;
            continue;
        }
        let address = parse_url(url)?;
        if !crawler.allows(&address).await? {
            *skipped.entry("robots").or_default() += 1;
            continue;
        }
        let html = match crawler.page(address).await {
            Ok(html) => html,
            Err(err) => {
                tracing::warn!(url, error = %err, "could not fetch a recipe");
                *skipped.entry("fetch").or_default() += 1;
                continue;
            }
        };
        match Draft::from_html(&html, key, url, *method, &source.categories) {
            Ok(draft) => {
                recipes::Model::create(&ctx.db, &draft).await?;
                imported += 1;
            }
            Err(reason) => *skipped.entry(reason.key()).or_default() += 1,
        }
    }

    let reasons: Vec<String> = skipped
        .iter()
        .map(|(reason, count)| format!("{reason}={count}"))
        .collect();
    println!(
        "{key}: {} found, {known} already stored, {imported} imported, skipped: {}",
        found.len(),
        if reasons.is_empty() {
            "none".to_owned()
        } else {
            reasons.join(" ")
        }
    );
    Ok(())
}

/// Lists the recipe URLs of a source. The method is known when the site has a
/// listing for it.
async fn discover(
    crawler: &mut Crawler,
    settings: &RecipeSettings,
    source: &RecipeSource,
) -> Result<Vec<(String, Option<Method>)>> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();

    if let Some(sitemap) = &source.sitemap {
        let pattern = compile(&sitemap.pattern)?;
        let response = crawler.listing(&sitemap.url).await?;
        let xml = response
            .error_for_status()
            .or_err_with(|| format!("could not fetch {}", sitemap.url))?
            .text()
            .await
            .or_err_with(|| format!("could not fetch {}", sitemap.url))?;
        for url in sitemap_urls(&xml, &pattern) {
            if seen.insert(url.clone()) {
                found.push((url, None));
            }
        }
    }

    if source.listings.is_empty() {
        return Ok(found);
    }
    let pattern = source.link_pattern.as_deref().ok_or_else(|| {
        Error::string(&format!(
            "recipe source {} has listings but no link_pattern",
            source.key
        ))
    })?;
    let pattern = compile(pattern)?;
    for listing in &source.listings {
        for page in 1..=settings.max_listing_pages {
            let url = if page == 1 {
                listing.url.clone()
            } else {
                format!("{}page/{page}/", listing.url)
            };
            let response = crawler.listing(&url).await?;
            // The page after the last is a 404 that still links to recipes, so
            // its body must not be read.
            if !response.status().is_success() {
                if page == 1 {
                    return Err(Error::string(&format!(
                        "{url} returned HTTP {}",
                        response.status().as_u16()
                    )));
                }
                break;
            }
            let html = response
                .text()
                .await
                .or_err_with(|| format!("could not fetch {url}"))?;
            let before = found.len();
            for url in listing_urls(&html, &pattern) {
                if seen.insert(url.clone()) {
                    found.push((url, Some(listing.method)));
                }
            }
            if found.len() == before {
                break;
            }
        }
    }
    Ok(found)
}

/// Fetches one page at a time, with a pause before each request.
struct Crawler {
    client: reqwest::Client,
    delay: Duration,
    /// Name that `robots.txt` files address this client by.
    product: String,
    /// Rules by origin.
    robots: HashMap<String, Robots>,
}

impl Crawler {
    fn new(settings: &NutritionSettings) -> Result<Self> {
        let product = settings.user_agent.split('/').next().unwrap_or_default();
        Ok(Self {
            client: reqwest::Client::builder()
                .user_agent(&settings.user_agent)
                .timeout(TIMEOUT)
                .build()
                .or_err("could not create the HTTP client")?,
            delay: Duration::from_millis(settings.recipes.delay_ms),
            product: product.to_owned(),
            robots: HashMap::new(),
        })
    }

    async fn get(&self, url: Url) -> reqwest::Result<Response> {
        tokio::time::sleep(self.delay).await;
        self.client.get(url).send().await
    }

    async fn page(&self, url: Url) -> reqwest::Result<String> {
        self.get(url).await?.error_for_status()?.text().await
    }

    /// Fetches a page that lists recipes, whatever its status.
    async fn listing(&mut self, url: &str) -> Result<Response> {
        let address = parse_url(url)?;
        if !self.allows(&address).await? {
            return Err(Error::string(&format!("robots.txt disallows {url}")));
        }
        self.get(address)
            .await
            .or_err_with(|| format!("could not fetch {url}"))
    }

    async fn allows(&mut self, url: &Url) -> Result<bool> {
        let origin = url.origin().ascii_serialization();
        if !self.robots.contains_key(&origin) {
            let robots = self.fetch_robots(&origin).await?;
            self.robots.insert(origin.clone(), robots);
        }
        let path = url.query().map_or_else(
            || url.path().to_owned(),
            |query| format!("{}?{query}", url.path()),
        );
        Ok(self
            .robots
            .get(&origin)
            .is_some_and(|robots| robots.allows(&path)))
    }

    async fn fetch_robots(&self, origin: &str) -> Result<Robots> {
        let url = format!("{origin}/robots.txt");
        let response = self
            .get(parse_url(&url)?)
            .await
            .or_err_with(|| format!("could not fetch {url}"))?;
        let status = response.status();
        if status.is_client_error() {
            return Ok(Robots::default());
        }
        if !status.is_success() {
            return Err(Error::string(&format!(
                "{url} returned HTTP {}",
                status.as_u16()
            )));
        }
        let text = response
            .text()
            .await
            .or_err_with(|| format!("could not fetch {url}"))?;
        Ok(Robots::parse(&text, &self.product))
    }
}

fn parse_url(url: &str) -> Result<Url> {
    Url::parse(url).or_err_with(|| format!("invalid URL: {url}"))
}

fn compile(pattern: &str) -> Result<Regex> {
    Regex::new(pattern).or_err_with(|| format!("invalid pattern: {pattern}"))
}

/// The locations in a sitemap that match `pattern`.
#[must_use]
pub fn sitemap_urls(xml: &str, pattern: &Regex) -> Vec<String> {
    LOC.captures_iter(xml)
        .map(|location| location[1].to_owned())
        .filter(|url| pattern.is_match(url))
        .collect()
}

/// The first capture group of every match, without duplicates.
#[must_use]
pub fn listing_urls(html: &str, link_pattern: &Regex) -> Vec<String> {
    let mut seen = HashSet::new();
    link_pattern
        .captures_iter(html)
        .filter_map(|link| link.get(1))
        .map(|url| url.as_str())
        .filter(|url| seen.insert(*url))
        .map(str::to_owned)
        .collect()
}

/// The `robots.txt` rules for one client. The default allows everything.
#[derive(Default)]
pub struct Robots {
    rules: Vec<Rule>,
}

struct Rule {
    allow: bool,
    /// Length of the pattern as written: the longest match decides.
    length: usize,
    path: Regex,
}

impl Rule {
    fn new(allow: bool, pattern: &str) -> Option<Self> {
        let (prefix, end) = pattern
            .strip_suffix('$')
            .map_or((pattern, ""), |prefix| (prefix, "$"));
        let parts: Vec<String> = prefix.split('*').map(regex::escape).collect();
        Some(Self {
            allow,
            length: pattern.len(),
            path: Regex::new(&format!("^{}{end}", parts.join(".*"))).ok()?,
        })
    }
}

impl Robots {
    /// Reads the groups that name `product`, or the `*` groups if none does.
    #[must_use]
    pub fn parse(text: &str, product: &str) -> Self {
        let product = product.to_lowercase();
        let mut named = None;
        let mut general = Vec::new();

        // Agents of the current group, and whether its rules have started.
        let mut is_named = false;
        let mut is_general = false;
        let mut in_rules = true;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default();
            let Some((field, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            let allow = match field.trim().to_lowercase().as_str() {
                "user-agent" => {
                    if in_rules {
                        (is_named, is_general, in_rules) = (false, false, false);
                    }
                    if value == "*" {
                        is_general = true;
                    } else if !value.is_empty() && product.contains(&value.to_lowercase()) {
                        is_named = true;
                        // A group without rules still replaces the `*` groups.
                        named.get_or_insert_with(Vec::new);
                    }
                    continue;
                }
                "allow" => true,
                "disallow" => false,
                _ => continue,
            };
            in_rules = true;
            if value.is_empty() {
                continue;
            }
            if is_named {
                named
                    .get_or_insert_with(Vec::new)
                    .extend(Rule::new(allow, value));
            }
            if is_general {
                general.extend(Rule::new(allow, value));
            }
        }

        Self {
            rules: named.unwrap_or(general),
        }
    }

    #[must_use]
    pub fn allows(&self, path_and_query: &str) -> bool {
        self.rules
            .iter()
            .filter(|rule| rule.path.is_match(path_and_query))
            .max_by_key(|rule| (rule.length, rule.allow))
            .is_none_or(|rule| rule.allow)
    }
}
