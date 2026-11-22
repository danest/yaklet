//! The workspace's sites: what's deployed in the company's Cloudflare
//! account, read with the vault's `CLOUDFLARE_API_TOKEN`, and the agents'
//! answers that link to them.
//!
//! The list is kept for a minute, so opening it often doesn't ask
//! Cloudflare each time. When an agent's answer ends, the addresses it
//! links to are remembered with it (`site_mentions`), so a site can say
//! which conversation it came from, to those who can see it.

use serde_json::Value;
use worker::js_sys;
use yaklet_protocol::api::{Site, SiteFrom, Sites};
use yaklet_protocol::{find_links, link_url};

use super::*;

const CLOUDFLARE_API: &str = "https://api.cloudflare.com/client/v4";
/// How long the list is kept before Cloudflare is asked again.
const SITES_KEPT_MS: i64 = 60 * 1000;
/// Most links of one answer remembered.
const MAX_LINKS_REMEMBERED: usize = 20;

#[derive(Deserialize)]
struct MentionRow {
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
        let now = now_ms();
        let kept = self
            .sites_kept
            .borrow()
            .clone()
            .filter(|(at, _)| !fresh && now - at < SITES_KEPT_MS);
        let mut sites = match kept {
            Some((_, sites)) => sites,
            None => {
                let sites = self.fetch_sites().await?;
                *self.sites_kept.borrow_mut() = Some((now, sites.clone()));
                sites
            }
        };
        for site in &mut sites.sites {
            site.from = self.site_from(site, &caller.user_id)?;
        }
        Ok(sites)
    }

    /// Where `site` came up last, among the answers `user_id` can see.
    fn site_from(&self, site: &Site, user_id: &str) -> Api<Option<SiteFrom>> {
        let mut found: Option<SiteFrom> = None;
        for url in &site.urls {
            let Some(host) = Url::parse(url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string))
            else {
                continue;
            };
            let row: Option<MentionRow> = self
                .sql
                .exec(
                    "SELECT channel_id, message_id, parent_id, agent_id, at_ms FROM site_mentions
                     WHERE host = ?",
                    vec![host.into()],
                )?
                .to_array()?
                .pop();
            let Some(row) = row else { continue };
            if self.visible_channel(&row.channel_id, user_id).is_err() {
                continue;
            }
            if found.as_ref().is_none_or(|known| row.at_ms > known.at_ms) {
                found = Some(SiteFrom {
                    channel_id: row.channel_id,
                    message_id: row.message_id,
                    parent_id: row.parent_id,
                    agent_id: row.agent_id,
                    at_ms: row.at_ms,
                });
            }
        }
        Ok(found)
    }

    /// Remembers the addresses an agent's answer links to, now that it's
    /// written, so the sites at them can say where they came from.
    pub(super) fn remember_site_links(&self, message: &Message) -> Api<()> {
        for range in find_links(&message.body)
            .into_iter()
            .take(MAX_LINKS_REMEMBERED)
        {
            let url = link_url(&message.body[range]);
            let Some(host) = Url::parse(&url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_string))
            else {
                continue;
            };
            self.sql.exec(
                "INSERT INTO site_mentions (host, channel_id, message_id, parent_id, agent_id, at_ms)
                 VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (host) DO UPDATE SET channel_id = excluded.channel_id,
                     message_id = excluded.message_id, parent_id = excluded.parent_id,
                     agent_id = excluded.agent_id, at_ms = excluded.at_ms",
                vec![
                    host.into(),
                    message.channel_id.clone().into(),
                    message.id.into(),
                    message.parent_id.into(),
                    message.author_id.clone().into(),
                    now_ms().into(),
                ],
            )?;
        }
        Ok(())
    }

    /// Asks Cloudflare what's deployed: the account's Workers, with their
    /// custom domains and workers.dev addresses, and its Pages projects.
    /// What can't be read is said in `problem`, with whatever could.
    async fn fetch_sites(&self) -> Api<Sites> {
        // A development server can be pointed at script/fake-cloudflare.
        let base = match self.secret_value("CLOUDFLARE_API_BASE")? {
            Some(base) if self.trace => base,
            _ => CLOUDFLARE_API.to_string(),
        };
        let Some(token) = self.secret_value("CLOUDFLARE_API_TOKEN")? else {
            return Ok(problem(
                "Add CLOUDFLARE_API_TOKEN to the vault: an API token that can read your \
                 account's Workers and Pages.",
            ));
        };
        let api = |path: String| {
            let (base, token) = (base.clone(), token.clone());
            async move { cloudflare(&base, &token, &path).await }
        };
        let (account, name) = match self.secret_value("CLOUDFLARE_ACCOUNT_ID")? {
            Some(id) => {
                let name = api(format!("/accounts/{id}"))
                    .await
                    .ok()
                    .and_then(|account| account["name"].as_str().map(str::to_string));
                (id, name)
            }
            None => match api("/accounts".to_string()).await {
                Ok(accounts) => match accounts[0]["id"].as_str() {
                    Some(id) => (
                        id.to_string(),
                        accounts[0]["name"].as_str().map(str::to_string),
                    ),
                    None => {
                        return Ok(problem("The token can’t see any Cloudflare account."));
                    }
                },
                Err(why) => return Ok(problem(&format!("Cloudflare said: {why}"))),
            },
        };
        let mut sites: Vec<Site> = Vec::new();
        let mut problems: Vec<String> = Vec::new();

        let subdomain = api(format!("/accounts/{account}/workers/subdomain"))
            .await
            .ok()
            .and_then(|found| found["subdomain"].as_str().map(str::to_string));
        let domains = api(format!("/accounts/{account}/workers/domains"))
            .await
            .unwrap_or(Value::Null);
        match api(format!("/accounts/{account}/workers/scripts")).await {
            Ok(scripts) => {
                for script in scripts.as_array().into_iter().flatten() {
                    let Some(id) = script["id"].as_str() else {
                        continue;
                    };
                    let mut urls: Vec<String> = domains
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|domain| domain["service"].as_str() == Some(id))
                        .filter_map(|domain| domain["hostname"].as_str())
                        .map(|host| format!("https://{host}"))
                        .collect();
                    if let Some(subdomain) = &subdomain {
                        urls.push(format!("https://{id}.{subdomain}.workers.dev"));
                    }
                    sites.push(Site {
                        name: id.to_string(),
                        kind: "worker".to_string(),
                        urls,
                        updated_at_ms: time(&script["modified_on"]),
                        from: None,
                    });
                }
            }
            Err(why) => problems.push(format!("Workers couldn’t be listed: {why}")),
        }
        match api(format!("/accounts/{account}/pages/projects?per_page=100")).await {
            Ok(projects) => {
                for project in projects.as_array().into_iter().flatten() {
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

/// Asks Cloudflare's API at `base` for `path` with `token`: its `result`, or
/// what it said went wrong.
async fn cloudflare(base: &str, token: &str, path: &str) -> Result<Value, String> {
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
    Ok(body["result"].clone())
}
