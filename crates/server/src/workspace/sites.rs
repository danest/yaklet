//! The workspace's sites: what's deployed in the company's Cloudflare
//! account, read with the vault's `CLOUDFLARE_API_TOKEN`, and the agents'
//! answers that link to them.
//!
//! The list is kept for a minute, and read again at most every 15 seconds
//! when asked for fresh, with requests at the same time sharing one read,
//! so nobody can use up the account's API limit (1,200 calls in 5 minutes,
//! for the token's owner everywhere). When an agent's answer ends, the
//! addresses it links to are remembered with it (`site_links`), so a site
//! can say which answer it came from, to those who can see it.

use std::time::Duration;

use futures_util::future::{Either, join4, select};
use serde_json::Value;
use worker::{Delay, js_sys};
use yaklet_protocol::api::{Site, SiteFrom, Sites};
use yaklet_protocol::{find_links, link_url};

use super::*;

const CLOUDFLARE_API: &str = "https://api.cloudflare.com/client/v4";
/// How long the list is kept before Cloudflare is asked again.
const SITES_KEPT_MS: i64 = 60 * 1000;
/// Asked for fresh, it's read again at most this often.
const FRESH_EVERY_MS: i64 = 15 * 1000;
/// Longest each of Cloudflare's answers is waited for.
const CLOUDFLARE_WAIT: Duration = Duration::from_secs(8);
/// Pages projects come 10 at a time; at most this many pages of them.
const MAX_PROJECT_PAGES: u64 = 10;
/// Most links of one answer remembered.
const MAX_LINKS_REMEMBERED: usize = 20;
/// Most answers remembered linking to one address.
const MAX_LINKS_PER_HOST: i64 = 20;
/// What it says without a token.
const ADD_A_TOKEN: &str = "Add Cloudflare on the Integrations page, with an API token that can \
     read your account's Workers and Pages.";

#[derive(Deserialize)]
struct LinkRow {
    channel_id: String,
    message_id: i64,
    parent_id: Option<i64>,
    agent_id: String,
    at_ms: i64,
}

impl Workspace {
    /// The company's sites, as `caller` sees them: each with the answer
    /// that linked to it, if they can see that answer.
    pub(super) async fn sites(&self, caller: &Identity, fresh: bool) -> Api<Sites> {
        let mut sites = self.kept_sites(fresh).await?;
        for site in &mut sites.sites {
            site.from = self.site_from(site, &caller.user_id)?;
        }
        Ok(sites)
    }

    /// The sites as Cloudflare said lately, or now if that's too long ago:
    /// one request asks, and any meanwhile wait for its answer.
    async fn kept_sites(&self, fresh: bool) -> Api<Sites> {
        let mut waited = false;
        for _ in 0..100 {
            if !self.sites_fetching.get() {
                break;
            }
            waited = true;
            Delay::from(Duration::from_millis(100)).await;
        }
        let at_most = if fresh { FRESH_EVERY_MS } else { SITES_KEPT_MS };
        let kept = self.sites_kept.borrow().clone();
        if let Some((at, sites)) = kept
            && (waited || now_ms() - at < at_most)
        {
            return Ok(sites);
        }
        self.sites_fetching.set(true);
        // A change to the vault while Cloudflare's asked makes this answer
        // out of date: it's given, not kept.
        let generation = self.sites_generation.get();
        let fetched = self.fetch_sites().await;
        self.sites_fetching.set(false);
        let sites = fetched?;
        if self.sites_generation.get() == generation {
            *self.sites_kept.borrow_mut() = Some((now_ms(), sites.clone()));
        }
        Ok(sites)
    }

    /// The vault changed: the sites are read again next time, with what's
    /// in it now.
    pub(super) fn forget_sites(&self) {
        self.sites_generation.set(self.sites_generation.get() + 1);
        *self.sites_kept.borrow_mut() = None;
    }

    /// The answer `site` came from, among those `user_id` can see: the
    /// first to link to it since it was last deployed, as the one that
    /// deployed it, or failing that the latest before. A Pages deployment's
    /// own address (`<hash>.<project>.pages.dev`) and a Worker's preview
    /// (`<preview>-<name>.<subdomain>.workers.dev`) count as the site's.
    fn site_from(&self, site: &Site, user_id: &str) -> Api<Option<SiteFrom>> {
        let mut rows: Vec<LinkRow> = Vec::new();
        for url in &site.urls {
            let Some(host) = Url::parse(url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string))
            else {
                continue;
            };
            // A Pages deployment's own address ends with its project's, a
            // Worker preview's with its Worker's. Compared by how it ends,
            // not with LIKE, whose patterns a Durable Object keeps to 50
            // bytes, less than many real addresses.
            let within = if host.ends_with(".pages.dev") {
                format!(".{host}")
            } else if host.ends_with(".workers.dev") {
                format!("-{host}")
            } else {
                String::new()
            };
            rows.extend(
                self.sql
                    .exec(
                        "SELECT channel_id, message_id, parent_id, agent_id, at_ms FROM site_links
                         WHERE host = ?1
                            OR (?2 != '' AND length(host) > length(?2)
                                AND substr(host, -length(?2)) = ?2)
                         ORDER BY at_ms DESC LIMIT 200",
                        vec![host.into(), within.into()],
                    )?
                    .to_array::<LinkRow>()?,
            );
        }
        let mut seen: HashMap<String, bool> = HashMap::new();
        rows.retain(|row| {
            *seen
                .entry(row.channel_id.clone())
                .or_insert_with(|| self.visible_channel(&row.channel_id, user_id).is_ok())
        });
        rows.sort_by_key(|row| row.at_ms);
        let deployed = site.updated_at_ms.unwrap_or(i64::MAX);
        let chosen = match rows.iter().position(|row| row.at_ms >= deployed) {
            Some(first_since) => rows.swap_remove(first_since),
            None => match rows.pop() {
                Some(latest) => latest,
                None => return Ok(None),
            },
        };
        Ok(Some(SiteFrom {
            channel_id: chosen.channel_id,
            message_id: chosen.message_id,
            parent_id: chosen.parent_id,
            agent_id: chosen.agent_id,
            at_ms: chosen.at_ms,
        }))
    }

    /// Remembers the addresses an agent's answer links to, now that it's
    /// written, so the sites at them can say where they came from: what it
    /// linked to before and doesn't now is forgotten.
    pub(super) fn remember_site_links(&self, message: &Message) -> Api<()> {
        let mut hosts: Vec<String> = Vec::new();
        for range in find_links(&message.body) {
            let url = link_url(&message.body[range]);
            if let Some(host) = Url::parse(&url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string))
                && !hosts.contains(&host)
            {
                hosts.push(host);
            }
            if hosts.len() == MAX_LINKS_REMEMBERED {
                break;
            }
        }
        #[derive(Deserialize)]
        struct Host {
            host: String,
        }
        let before: Vec<Host> = self
            .sql
            .exec(
                "SELECT host FROM site_links WHERE message_id = ?",
                vec![message.id.into()],
            )?
            .to_array()?;
        for gone in before.iter().filter(|row| !hosts.contains(&row.host)) {
            self.sql.exec(
                "DELETE FROM site_links WHERE host = ? AND message_id = ?",
                vec![gone.host.clone().into(), message.id.into()],
            )?;
        }
        let now = now_ms();
        for host in hosts {
            // Said again, as an answer sent once more, it's when it was
            // first said that counts.
            self.sql.exec(
                "INSERT INTO site_links (host, message_id, channel_id, parent_id, agent_id, at_ms)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (host, message_id) DO NOTHING",
                vec![
                    host.clone().into(),
                    message.id.into(),
                    message.channel_id.clone().into(),
                    message.parent_id.into(),
                    message.author_id.clone().into(),
                    now.into(),
                ],
            )?;
            self.sql.exec(
                "DELETE FROM site_links WHERE host = ? AND message_id NOT IN
                     (SELECT message_id FROM site_links WHERE host = ?
                      ORDER BY at_ms DESC LIMIT ?)",
                vec![host.clone().into(), host.into(), MAX_LINKS_PER_HOST.into()],
            )?;
        }
        Ok(())
    }

    /// Where Cloudflare's API is: on a development server, the vault's
    /// `CLOUDFLARE_API_BASE` if it's on this computer (for
    /// script/fake-cloudflare); otherwise, always Cloudflare.
    fn cloudflare_base(&self) -> Api<String> {
        if self.trace
            && let Some(base) = self.secret_value("CLOUDFLARE_API_BASE")?
            && on_this_computer(&base)
        {
            return Ok(base);
        }
        Ok(CLOUDFLARE_API.to_string())
    }

    /// Asks Cloudflare what's deployed: the account's Workers, with their
    /// custom domains, routes and workers.dev addresses, and its Pages
    /// projects. What can't be read is said in `problem`, with whatever
    /// could.
    async fn fetch_sites(&self) -> Api<Sites> {
        let Some(token) = self.secret_value("CLOUDFLARE_API_TOKEN")? else {
            return Ok(problem(ADD_A_TOKEN));
        };
        let base = self.cloudflare_base()?;
        let api = |path: String| {
            let (base, token) = (base.clone(), token.clone());
            async move { cloudflare(&base, &token, &path).await }
        };
        let (account, name) = match self.secret_value("CLOUDFLARE_ACCOUNT_ID")? {
            Some(id) => {
                let name = api(format!("/accounts/{id}"))
                    .await
                    .ok()
                    .and_then(|account| account["result"]["name"].as_str().map(str::to_string));
                (id, name)
            }
            None => match api("/accounts".to_string()).await {
                Ok(accounts) => match accounts["result"][0]["id"].as_str() {
                    Some(id) => (
                        id.to_string(),
                        accounts["result"][0]["name"].as_str().map(str::to_string),
                    ),
                    None => return Ok(problem("The token can’t see any Cloudflare account.")),
                },
                Err(why) => return Ok(problem(&format!("Cloudflare said: {why}"))),
            },
        };
        // Cloudflare names an account after its owner's email address
        // unless it's renamed: that's not for everyone to see.
        let name = name.filter(|name| !name.contains('@'));
        let projects = async {
            let mut projects: Vec<Value> = Vec::new();
            for page in 1..=MAX_PROJECT_PAGES {
                let listed = api(format!(
                    "/accounts/{account}/pages/projects?per_page=10&page={page}"
                ))
                .await?;
                let got = listed["result"].as_array().cloned().unwrap_or_default();
                let total = listed["result_info"]["total_pages"].as_u64().unwrap_or(1);
                let short = got.len() < 10;
                projects.extend(got);
                if short || page >= total {
                    break;
                }
            }
            Ok::<_, String>(projects)
        };
        let (subdomain, domains, scripts, projects) = join4(
            api(format!("/accounts/{account}/workers/subdomain")),
            api(format!("/accounts/{account}/workers/domains")),
            api(format!("/accounts/{account}/workers/scripts")),
            projects,
        )
        .await;
        let mut sites: Vec<Site> = Vec::new();
        let mut problems: Vec<String> = Vec::new();
        let subdomain = match subdomain {
            Ok(found) => found["result"]["subdomain"].as_str().map(str::to_string),
            Err(why) => {
                problems.push(format!("The workers.dev subdomain couldn’t be read: {why}"));
                None
            }
        };
        let domains = match domains {
            Ok(found) => found["result"].as_array().cloned().unwrap_or_default(),
            Err(why) => {
                problems.push(format!("Custom domains couldn’t be listed: {why}"));
                Vec::new()
            }
        };
        match scripts {
            Ok(scripts) => {
                for script in scripts["result"].as_array().into_iter().flatten() {
                    let Some(id) = script["id"].as_str() else {
                        continue;
                    };
                    sites.push(worker_site(id, script, &domains, subdomain.as_deref()));
                }
            }
            Err(why) => problems.push(format!("Workers couldn’t be listed: {why}")),
        }
        match projects {
            Ok(projects) => {
                for project in &projects {
                    let Some(name) = project["name"].as_str() else {
                        continue;
                    };
                    let mut urls: Vec<String> = project["domains"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .filter(|domain| !domain.ends_with(".pages.dev"))
                        .map(|domain| format!("https://{domain}"))
                        .collect();
                    if let Some(subdomain) = project["subdomain"].as_str() {
                        urls.push(format!("https://{subdomain}"));
                    }
                    sites.push(Site {
                        name: name.to_string(),
                        kind: "pages".to_string(),
                        urls,
                        updated_at_ms: time(&project["latest_deployment"]["created_on"])
                            .or_else(|| time(&project["created_on"])),
                        from: None,
                    });
                }
            }
            Err(why) => problems.push(format!("Pages projects couldn’t be listed: {why}")),
        }
        sites.sort_by_key(|site| std::cmp::Reverse(site.updated_at_ms));
        Ok(Sites {
            account: name,
            sites,
            problem: (!problems.is_empty()).then(|| problems.join(" ")),
        })
    }
}

/// A Worker, with where it's served: its custom domains, its routes (those
/// that name a host), and, as wrangler deploys by default, its workers.dev
/// address only if it has neither. One that answers no requests (only on
/// a schedule, say) has no address.
fn worker_site(id: &str, script: &Value, domains: &[Value], subdomain: Option<&str>) -> Site {
    let serves = script["handlers"]
        .as_array()
        .is_none_or(|handlers| handlers.iter().any(|handler| handler == "fetch"));
    let mut urls: Vec<String> = Vec::new();
    let custom = domains
        .iter()
        .filter(|domain| domain["service"].as_str() == Some(id))
        .filter_map(|domain| domain["hostname"].as_str());
    let routes: Vec<&str> = script["routes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|route| route["pattern"].as_str())
        .collect();
    for host in custom.chain(routes.iter().filter_map(|pattern| route_host(pattern))) {
        let url = format!("https://{host}");
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    if let Some(subdomain) = subdomain
        && urls.is_empty()
        && routes.is_empty()
    {
        urls.push(format!("https://{id}.{subdomain}.workers.dev"));
    }
    if !serves {
        urls.clear();
    }
    Site {
        name: id.to_string(),
        kind: "worker".to_string(),
        urls,
        updated_at_ms: time(&script["modified_on"]),
        from: None,
    }
}

/// The host a route's pattern names, as `example.com/*` does, unless it
/// has a wildcard in it.
fn route_host(pattern: &str) -> Option<&str> {
    let pattern = pattern
        .strip_prefix("https://")
        .or_else(|| pattern.strip_prefix("http://"))
        .unwrap_or(pattern);
    let host = pattern.split('/').next()?;
    (!host.is_empty() && !host.contains('*')).then_some(host)
}

/// Whether `base` is an address on this computer.
pub(super) fn on_this_computer(base: &str) -> bool {
    Url::parse(base)
        .is_ok_and(|url| matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
}

fn problem(why: &str) -> Sites {
    Sites {
        problem: Some(why.to_string()),
        ..Sites::default()
    }
}

/// A time Cloudflare gave, as milliseconds since the Unix epoch.
fn time(value: &Value) -> Option<i64> {
    let ms = js_sys::Date::parse(value.as_str()?);
    ms.is_finite().then_some(ms as i64)
}

/// Asks Cloudflare's API at `base` for `path` with `token`: what it
/// answered, or what it said went wrong, waiting at most
/// [`CLOUDFLARE_WAIT`].
async fn cloudflare(base: &str, token: &str, path: &str) -> Result<Value, String> {
    let asked = Box::pin(ask_cloudflare(base, token, path));
    let late = Box::pin(Delay::from(CLOUDFLARE_WAIT));
    match select(asked, late).await {
        Either::Left((answer, _)) => answer,
        Either::Right(_) => Err("it took too long to answer".to_string()),
    }
}

async fn ask_cloudflare(base: &str, token: &str, path: &str) -> Result<Value, String> {
    let headers = Headers::new();
    headers
        .set("Authorization", &format!("Bearer {token}"))
        .map_err(|error| error.to_string())?;
    let mut init = RequestInit::new();
    init.with_headers(headers);
    let request = Request::new_with_init(&format!("{base}{path}"), &init)
        .map_err(|error| error.to_string())?;
    let mut response = Fetch::Request(request)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: Value = response
        .json()
        .await
        .map_err(|_| format!("an answer that isn’t JSON ({})", response.status_code()))?;
    if body["success"].as_bool() != Some(true) {
        return Err(body["errors"][0]["message"]
            .as_str()
            .unwrap_or("it refused")
            .to_string());
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_stands_in_for_cloudflare() {
        assert!(on_this_computer("http://localhost:8799"));
        assert!(on_this_computer("http://127.0.0.1:8799"));
        assert!(on_this_computer("http://[::1]:8799"));
        assert!(!on_this_computer("https://evil.example"));
        assert!(!on_this_computer("http://localhost.evil.example"));
        assert!(!on_this_computer("not a url"));
    }

    #[test]
    fn a_route_names_its_host() {
        assert_eq!(route_host("api.example.com/*"), Some("api.example.com"));
        assert_eq!(route_host("https://example.com/app"), Some("example.com"));
        assert_eq!(route_host("*.example.com/*"), None);
        assert_eq!(route_host("*example.com/*"), None);
    }

    #[test]
    fn a_worker_is_on_workers_dev_only_without_an_address_of_its_own() {
        let domains = [serde_json::json!({"hostname": "stats.example", "service": "stats"})];
        let plain = worker_site("plain", &serde_json::json!({}), &domains, Some("co"));
        assert_eq!(plain.urls, ["https://plain.co.workers.dev"]);
        let custom = worker_site("stats", &serde_json::json!({}), &domains, Some("co"));
        assert_eq!(custom.urls, ["https://stats.example"]);
        let routed = worker_site(
            "api",
            &serde_json::json!({"routes": [{"pattern": "api.example/*"}, {"pattern": "*.example/x"}]}),
            &domains,
            Some("co"),
        );
        assert_eq!(routed.urls, ["https://api.example"]);
        let cron = worker_site(
            "nightly",
            &serde_json::json!({"handlers": ["scheduled"]}),
            &domains,
            Some("co"),
        );
        assert!(cron.urls.is_empty());
    }
}
