//! The Integrations page: the services a workspace's agents use, set up once
//! for everyone. What's set up is listed first, with whether it's on and
//! what's left to spend; "Add an integration" lists the rest. Each opens to
//! what it's for, how to get its key, step by step, and what agents may do
//! with it.
//!
//! - **TinyFish:** web search and reading pages (see the server's web.rs).
//! - **Models:** OpenRouter, Vercel's AI Gateway, Cloudflare's, or the
//!   models this server provides (models.rs).
//! - **Cloudflare:** deploying sites, with a token and account kept in the
//!   vault under the names its tools look for, so nobody has to know them.
//! - **Other keys:** anything else, in the vault, by name.
//!
//! Keys are taken from the clipboard, as the vault's are, so they're never
//! on screen, and are off the clipboard once saved.

use yaklet_protocol::api::{Balance, ModelGateway, ModelSource, Models, SetAi, SetModels};

use super::*;

/// The vault's names for the Cloudflare integration's token and account,
/// as wrangler and the server's Sites look for them.
const CLOUDFLARE_TOKEN: &str = "CLOUDFLARE_API_TOKEN";
const CLOUDFLARE_ACCOUNT: &str = "CLOUDFLARE_ACCOUNT_ID";

/// A step in setting one up, with a link to where it's done, by its label.
type Step = (&'static str, Option<(&'static str, &'static str)>);

/// Something the workspace's agents can use, set up on the Integrations
/// page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Integration {
    /// Web search and reading pages, through TinyFish.
    TinyFish,
    /// Models through a gateway, with the workspace's own key.
    Gateway(ModelGateway),
    /// The models this server provides: yaklet's, when we host it.
    ProvidedModels,
    /// Deploying to the company's Cloudflare account.
    Cloudflare,
    /// Any other key agents use, in the vault.
    OtherKeys,
}

impl Integration {
    fn id(self) -> &'static str {
        match self {
            Integration::TinyFish => "tinyfish",
            Integration::Gateway(ModelGateway::OpenRouter) => "openrouter",
            Integration::Gateway(ModelGateway::Vercel) => "vercel",
            Integration::Gateway(ModelGateway::Cloudflare) => "cloudflare-ai",
            Integration::ProvidedModels => "provided-models",
            Integration::Cloudflare => "cloudflare",
            Integration::OtherKeys => "other-keys",
        }
    }

    fn name(self, hosted: bool) -> String {
        match self {
            Integration::TinyFish => "TinyFish".to_string(),
            Integration::Gateway(gateway) => gateway.name().to_string(),
            Integration::ProvidedModels if hosted => "yaklet’s models".to_string(),
            Integration::ProvidedModels => "This server’s models".to_string(),
            Integration::Cloudflare => "Cloudflare".to_string(),
            Integration::OtherKeys => "Other keys".to_string(),
        }
    }

    /// What it gives agents, in a word or two.
    fn kind(self) -> &'static str {
        match self {
            Integration::TinyFish => "Web search",
            Integration::Gateway(_) | Integration::ProvidedModels => "Models",
            Integration::Cloudflare => "Sites",
            Integration::OtherKeys => "Vault",
        }
    }

    /// What it's for, in a line.
    fn about(self) -> &'static str {
        match self {
            Integration::TinyFish => {
                "Every agent here can search the web and read pages, whatever its owner has \
                 installed. Free within TinyFish’s daily allowance."
            }
            Integration::Gateway(ModelGateway::OpenRouter) => {
                "Agents here can use models from many companies with one OpenRouter key, paid \
                 from its credits."
            }
            Integration::Gateway(ModelGateway::Vercel) => {
                "Agents here can use models from many companies with one key, paid from your \
                 Vercel team’s AI Gateway Credits."
            }
            Integration::Gateway(ModelGateway::Cloudflare) => {
                "Agents here can use Workers AI models through your Cloudflare account’s AI \
                 Gateway."
            }
            Integration::ProvidedModels => {
                "Agents here can use models without a key of your own, up to a monthly limit."
            }
            Integration::Cloudflare => {
                "Everyone sees what’s deployed in your company’s Cloudflare account, and agents \
                 can deploy Workers and Pages sites to it."
            }
            Integration::OtherKeys => {
                "Any other key or token agents use, given to them by a name their tools look for."
            }
        }
    }

    /// Its badge's letters and colors.
    fn badge(self) -> (&'static str, u32) {
        match self {
            Integration::TinyFish => ("TF", 0x0e7c86),
            Integration::Gateway(ModelGateway::OpenRouter) => ("OR", 0x6d4ed8),
            Integration::Gateway(ModelGateway::Vercel) => ("▲", 0x111111),
            Integration::Gateway(ModelGateway::Cloudflare) => ("AI", 0xd9661e),
            Integration::ProvidedModels => ("y", BLUE),
            Integration::Cloudflare => ("CF", 0xf38020),
            Integration::OtherKeys => ("🔑", 0x51607a),
        }
    }
}

/// A key as it can be: printable ASCII, as it must be to go in a header,
/// and not the address of the page that makes them.
fn looks_like_key(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 512
        && text.bytes().all(|b| b.is_ascii_graphic())
        && !text.contains("://")
}

/// Tokens as people read them: 1.2M, 340k, 900.
fn tokens(n: u64) -> String {
    if n >= 1_000_000 {
        let millions = n as f64 / 1_000_000.0;
        if n >= 10_000_000 {
            format!("{millions:.0}M")
        } else {
            format!("{millions:.1}M")
        }
    } else if n >= 1_000 {
        format!("{}k", (n as f64 / 1_000.0).round() as u64)
    } else {
        n.to_string()
    }
}

impl Chat {
    // --- Loading ---

    /// Fetches everything the Integrations page shows: web search, models,
    /// the vault, the sites, and for owners and admins, what's left to
    /// spend.
    pub(super) fn load_integrations(&mut self, cx: &mut Context<Self>) {
        self.load_ai_settings(cx);
        self.load_web_settings(cx);
        self.load_models(cx);
        self.load_vault(cx);
        if !self.sites_loading {
            self.load_sites(false, cx);
        }
        self.load_balances(cx);
        let api = self.api.clone();
        cx.spawn(async move |this, cx| {
            let info = cx
                .background_executor()
                .spawn(async move { api.info() })
                .await;
            this.update(cx, |chat, cx| {
                if let Ok(info) = info {
                    chat.hosted = info.hosted;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Fetches the workspace's AI settings.
    fn load_ai_settings(&mut self, cx: &mut Context<Self>) {
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { api.ai_settings(&workspace) })
                .await;
            this.update(cx, |chat, cx| {
                chat.ai_settings = fetched.ok();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Turns AI features on or off: what's left out stays as it is.
    fn set_ai_features(&mut self, set: SetAi, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            move |api, workspace| api.set_ai(&workspace, &set),
            |chat, settings, _, cx| {
                // The apps follow the server's word to everyone.
                chat.ai_settings = Some(settings);
                cx.notify();
            },
        );
    }

    /// Fetches the workspace's web search.
    pub(super) fn load_web_settings(&mut self, cx: &mut Context<Self>) {
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { api.web_tools(&workspace) })
                .await;
            this.update(cx, |chat, cx| {
                // A server from before web search has none to show.
                chat.web_settings = fetched.ok();
                if let Some(web) = &chat.web_settings
                    && web.source == WebSource::Off
                {
                    chat.web_draft = WebToolSet {
                        search: web.search,
                        pages: web.pages,
                    };
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Fetches where the workspace's agents get models, filling in the
    /// form with what's chosen.
    fn load_models(&mut self, cx: &mut Context<Self>) {
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { api.models(&workspace) })
                .await;
            this.update(cx, |chat, cx| {
                // A server from before models has none to show.
                chat.models_settings = fetched.ok();
                chat.models_form_filled = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Fetches what's left to spend at each service with the workspace's
    /// own key. Owners and admins only.
    fn load_balances(&mut self, cx: &mut Context<Self>) {
        if !self.role.manages_people() {
            self.balances = None;
            return;
        }
        self.balances_loading = true;
        self.balances_asked += 1;
        let asked = self.balances_asked;
        let (api, workspace) = (self.api.clone(), self.workspace_id.clone());
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_executor()
                .spawn(async move { api.balances(&workspace) })
                .await;
            this.update(cx, |chat, cx| {
                // Overtaken by a newer ask, which knows the newer keys.
                if chat.balances_asked != asked {
                    return;
                }
                chat.balances_loading = false;
                // A server from before balances has none to say.
                chat.balances = fetched.ok();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // --- What's set up ---

    /// Whether `integration` is for agents, so out of sight while they're
    /// off.
    pub(super) fn for_agents(integration: Integration) -> bool {
        !matches!(integration, Integration::Cloudflare)
    }

    /// What's set up, in the order the page lists it.
    fn integrations_added(&self) -> Vec<Integration> {
        let mut added = self.integrations_set_up();
        if !self.ai.agents {
            added.retain(|&integration| !Self::for_agents(integration));
        }
        added
    }

    fn integrations_set_up(&self) -> Vec<Integration> {
        let mut added = Vec::new();
        if self
            .web_settings
            .as_ref()
            .is_some_and(|web| web.source != WebSource::Off)
        {
            added.push(Integration::TinyFish);
        }
        if let Some(models) = &self.models_settings {
            match (models.source, models.gateway) {
                (ModelSource::Own, Some(gateway)) => added.push(Integration::Gateway(gateway)),
                (ModelSource::Provided, _) => added.push(Integration::ProvidedModels),
                _ => {}
            }
        }
        if self.has_secret(CLOUDFLARE_TOKEN) {
            added.push(Integration::Cloudflare);
        }
        if !self.other_keys().is_empty() {
            added.push(Integration::OtherKeys);
        }
        added
    }

    /// What can be set up, and isn't.
    fn integrations_available(&self) -> Vec<Integration> {
        let added = self.integrations_added();
        let mut all = Vec::new();
        if self.web_settings.is_some() {
            all.push(Integration::TinyFish);
        }
        if let Some(models) = &self.models_settings {
            if models.provided.is_some() {
                all.push(Integration::ProvidedModels);
            }
            all.extend(
                [
                    ModelGateway::OpenRouter,
                    ModelGateway::Vercel,
                    ModelGateway::Cloudflare,
                ]
                .map(Integration::Gateway),
            );
        }
        if self.vault.is_some() {
            all.extend([Integration::Cloudflare, Integration::OtherKeys]);
        }
        all.retain(|one| !added.contains(one));
        if !self.ai.agents {
            all.retain(|&integration| !Self::for_agents(integration));
        }
        all
    }

    fn has_secret(&self, name: &str) -> bool {
        self.vault
            .as_ref()
            .is_some_and(|secrets| secrets.iter().any(|secret| secret.name == name))
    }

    /// The vault's secrets that aren't an integration's.
    fn other_keys(&self) -> Vec<&Secret> {
        self.vault
            .iter()
            .flatten()
            .filter(|secret| !matches!(secret.name.as_str(), CLOUDFLARE_TOKEN | CLOUDFLARE_ACCOUNT))
            .collect()
    }

    /// What's left to spend at `integration`'s service, as it says.
    fn balance_of(&self, integration: Integration) -> Option<&Balance> {
        let id = match integration {
            Integration::TinyFish => "tinyfish",
            Integration::Gateway(_) => "models",
            _ => return None,
        };
        self.balances
            .as_ref()?
            .iter()
            .find(|balance| balance.integration == id)
    }

    /// How `integration` is doing, in a line.
    fn integration_status(&self, integration: Integration) -> String {
        let whose = if self.hosted {
            "yaklet’s"
        } else {
            "this server’s"
        };
        match integration {
            Integration::TinyFish => {
                let Some(web) = &self.web_settings else {
                    return String::new();
                };
                let what = match (web.search, web.pages) {
                    (true, true) => "searching the web and reading pages",
                    (true, false) => "searching the web",
                    _ => "reading pages",
                };
                match web.source {
                    WebSource::Off => "Not set up.".to_string(),
                    WebSource::Provided if !web.on => format!(
                        "Off: {whose} TinyFish key isn’t provided any more. Use your own instead."
                    ),
                    WebSource::Provided => format!(
                        "On: {what}, with {whose} key. Today, {} of {} searches and {} of {} \
                         pages.",
                        web.searches_today,
                        web.provided_daily_searches.unwrap_or_default(),
                        web.pages_today,
                        web.provided_daily_pages.unwrap_or_default()
                    ),
                    WebSource::Own => format!(
                        "On: {what}, with the workspace’s key. Today, {} {} and {} {}.",
                        web.searches_today,
                        if web.searches_today == 1 {
                            "search"
                        } else {
                            "searches"
                        },
                        web.pages_today,
                        if web.pages_today == 1 {
                            "page"
                        } else {
                            "pages"
                        }
                    ),
                }
            }
            Integration::Gateway(gateway) => {
                let Some(models) = &self.models_settings else {
                    return String::new();
                };
                if models.source != ModelSource::Own || models.gateway != Some(gateway) {
                    return match (models.source, models.gateway) {
                        (ModelSource::Own, Some(other)) => format!(
                            "Not set up. Agents use {} now: this would take its place, and its \
                             key would be removed from the server.",
                            other.name()
                        ),
                        (ModelSource::Provided, _) => format!(
                            "Not set up. Agents use {whose} models now: this would take their \
                             place."
                        ),
                        _ => "Not set up.".to_string(),
                    };
                }
                format!("On, with the workspace’s key. {}", self.models_used(models))
            }
            Integration::ProvidedModels => {
                let Some(models) = &self.models_settings else {
                    return String::new();
                };
                if models.source != ModelSource::Provided {
                    return match (models.source, models.gateway) {
                        (ModelSource::Own, Some(other)) => format!(
                            "Not set up. Agents use {} now: this would take its place, and its \
                             key would be removed from the server.",
                            other.name()
                        ),
                        _ => "Not set up.".to_string(),
                    };
                }
                if models.provided.is_none() {
                    return format!(
                        "Off: {whose} models aren’t provided any more. Use a gateway of your own \
                         instead."
                    );
                }
                format!(
                    "On, through {}. {}",
                    models
                        .provided
                        .map(ModelGateway::name)
                        .unwrap_or("its gateway"),
                    self.models_used(models)
                )
            }
            Integration::Cloudflare => {
                if !self.has_secret(CLOUDFLARE_TOKEN) {
                    return "Not set up.".to_string();
                }
                match &self.sites {
                    None => "Asking Cloudflare…".to_string(),
                    Some(sites) => match (&sites.problem, &sites.account) {
                        (Some(problem), _) => problem.clone(),
                        (None, account) => format!(
                            "{}{} deployed.",
                            account
                                .as_ref()
                                .map(|account| format!("{account}: "))
                                .unwrap_or_default(),
                            match sites.sites.len() {
                                0 => "nothing".to_string(),
                                1 => "1 site".to_string(),
                                n => format!("{n} sites"),
                            }
                        ),
                    },
                }
            }
            Integration::OtherKeys => {
                let keys = self.other_keys();
                match keys.len() {
                    0 => "Nothing in the vault yet.".to_string(),
                    n => format!(
                        "{n} {}: {}",
                        if n == 1 { "key" } else { "keys" },
                        keys.iter()
                            .map(|secret| secret.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                }
            }
        }
    }

    /// This month's use of the workspace's models, and its limit.
    fn models_used(&self, models: &Models) -> String {
        let limits = [
            models.monthly_tokens,
            (models.source == ModelSource::Provided)
                .then_some(models.server_monthly_tokens)
                .flatten(),
        ];
        let limit = limits.into_iter().flatten().min();
        format!(
            "{} tokens this month{}.",
            tokens(models.used_tokens),
            limit
                .map(|limit| format!(" of {}", tokens(limit)))
                .unwrap_or_default()
        )
    }

    // --- Changing them ---

    /// The clipboard's text, as `what`: or what's wrong with it.
    fn clipboard_key(cx: &gpui::App, what: &str) -> Result<String, String> {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .map(|text| text.trim().to_string())
            .filter(|text| looks_like_key(text))
            .ok_or_else(|| format!("Copy the {what} first: the clipboard has no key on it."))
    }

    /// Whether `key` is what the steps also have you copy, an account or a
    /// gateway ID, rather than a token: 32 hex digits, as Cloudflare's
    /// account IDs are, or what's typed in `ids`.
    fn an_id_not_a_token(key: &str, ids: &[&str]) -> bool {
        (key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()))
            || ids.iter().any(|id| !id.is_empty() && *id == key)
    }

    /// Takes `key` off the clipboard, if it's still there, once it's saved.
    fn forget_clipboard(key: &str, cx: &mut Context<Self>) {
        let still = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .is_some_and(|text| text.trim() == key);
        if still {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    }

    fn say(&mut self, problem: impl Into<String>, cx: &mut Context<Self>) {
        self.problem = Some(problem.into());
        cx.notify();
    }

    /// Turns web search on with `source`, or off: with the workspace's own
    /// key, the clipboard's. `search` and `pages` change what agents may do
    /// with it; left out, they stay as they are.
    fn set_web(
        &mut self,
        source: WebSource,
        (search, pages): (Option<bool>, Option<bool>),
        new_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = if new_key {
            match Self::clipboard_key(cx, "TinyFish key") {
                Ok(key) => Some(key),
                Err(problem) => return self.say(problem, cx),
            }
        } else {
            None
        };
        let set = SetWebTools {
            source,
            key: key.clone(),
            search,
            pages,
        };
        self.run(
            window,
            cx,
            move |api, workspace| api.set_web_tools(&workspace, &set),
            move |chat, web, _, cx| {
                // Agents' tools follow the server's word to everyone, not
                // this answer, which could come after another admin's change.
                chat.web_settings = Some(web);
                if let Some(key) = &key {
                    Self::forget_clipboard(key, cx);
                }
                chat.load_balances(cx);
            },
        );
    }

    /// What TinyFish will let agents do, chosen before it's set up: nothing
    /// to send once it is.
    fn draft_tools(&self) -> (Option<bool>, Option<bool>) {
        match &self.web_settings {
            Some(web) if web.source == WebSource::Off => {
                (Some(self.web_draft.search), Some(self.web_draft.pages))
            }
            _ => (None, None),
        }
    }

    /// What agents may do with web search: changed at once if it's set
    /// up, or for when it is.
    fn toggle_web_tool(&mut self, search: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(web) = &self.web_settings else {
            return;
        };
        let current = if web.source == WebSource::Off {
            self.web_draft
        } else {
            WebToolSet {
                search: web.search,
                pages: web.pages,
            }
        };
        let mut next = current;
        if search {
            next.search = !next.search;
        } else {
            next.pages = !next.pages;
        }
        if !next.any() {
            return self.say(
                "Agents need to be able to do one of them: turn TinyFish off instead.",
                cx,
            );
        }
        if web.source == WebSource::Off {
            self.web_draft = next;
            cx.notify();
        } else {
            // Only the one changed, so another admin's change to the other
            // stays.
            let source = web.source;
            let change = if search {
                (Some(next.search), None)
            } else {
                (None, Some(next.pages))
            };
            self.set_web(source, change, false, window, cx);
        }
    }

    /// The models form's Cloudflare account and gateway, and the monthly
    /// limit: what's typed, checked.
    fn models_form(&self, cx: &gpui::App) -> Result<(String, String, Option<u64>), String> {
        let account = self
            .gateway_account_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        let gateway_id = self.gateway_id_input.read(cx).text().trim().to_string();
        let limit = self
            .models_limit_input
            .read(cx)
            .text()
            .chars()
            .filter(|c| !matches!(c, ',' | '_' | ' '))
            .collect::<String>();
        let limit = if limit.is_empty() {
            None
        } else {
            Some(limit.parse::<u64>().map_err(|_| {
                "The monthly limit is a number of tokens, or empty for none.".to_string()
            })?)
        };
        Ok((account, gateway_id, limit))
    }

    /// Fills in the models form with what's chosen, once.
    pub(super) fn fill_models_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(models) = &self.models_settings else {
            return;
        };
        if self.models_form_filled {
            return;
        }
        self.models_form_filled = true;
        let (account, gateway_id, limit) = (
            models.account.clone().unwrap_or_default(),
            models.gateway_id.clone().unwrap_or_default(),
            models
                .monthly_tokens
                .map(|limit| limit.to_string())
                .unwrap_or_default(),
        );
        self.gateway_account_input
            .update(cx, |input, cx| input.set_text(account, window, cx));
        self.gateway_id_input
            .update(cx, |input, cx| input.set_text(gateway_id, window, cx));
        self.models_limit_input
            .update(cx, |input, cx| input.set_text(limit, window, cx));
    }

    /// Sets where agents get models: `gateway` with the workspace's own
    /// key, the clipboard's if `new_key`; the server's with `None`; or none
    /// with `off`.
    fn set_models(
        &mut self,
        source: ModelSource,
        gateway: Option<ModelGateway>,
        new_key: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (account, gateway_id, monthly_tokens) = match self.models_form(cx) {
            Ok(form) => form,
            Err(problem) => return self.say(problem, cx),
        };
        let key = if new_key {
            let what = match gateway {
                Some(ModelGateway::Cloudflare) => "Cloudflare API token",
                Some(gateway) => match gateway {
                    ModelGateway::OpenRouter => "OpenRouter key",
                    _ => "AI Gateway key",
                },
                None => "key",
            };
            match Self::clipboard_key(cx, what) {
                Ok(key) => Some(key),
                Err(problem) => return self.say(problem, cx),
            }
        } else {
            None
        };
        let cloudflare = gateway == Some(ModelGateway::Cloudflare);
        if cloudflare
            && let Some(key) = &key
            && Self::an_id_not_a_token(key, &[&account, &gateway_id])
        {
            return self.say(
                "That’s an ID, not the API token: copy the token, then press the button.",
                cx,
            );
        }
        if source == ModelSource::Own && cloudflare && (account.is_empty() || gateway_id.is_empty())
        {
            return self.say(
                "Fill in the account ID and the gateway ID first: step 2 says where they are.",
                cx,
            );
        }
        let set = SetModels {
            source,
            gateway: (source == ModelSource::Own).then_some(gateway).flatten(),
            key: key.clone(),
            account: (source == ModelSource::Own && cloudflare).then_some(account),
            gateway_id: (source == ModelSource::Own && cloudflare).then_some(gateway_id),
            monthly_tokens: (source != ModelSource::Off)
                .then_some(monthly_tokens)
                .flatten(),
        };
        self.run(
            window,
            cx,
            move |api, workspace| api.set_models(&workspace, &set),
            move |chat, models, _, cx| {
                chat.models_settings = Some(models);
                if let Some(key) = &key {
                    Self::forget_clipboard(key, cx);
                }
                chat.load_balances(cx);
            },
        );
    }

    /// Saves the clipboard's Cloudflare API token in the vault, with the
    /// account ID typed, under the names wrangler and Sites look for: for
    /// owners' and admins' agents, unless the token's chosen others.
    fn set_cloudflare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let token = match Self::clipboard_key(cx, "Cloudflare API token") {
            Ok(token) => token,
            Err(problem) => return self.say(problem, cx),
        };
        if let Some(problem) = yaklet_protocol::api::secret_value_problem(&token) {
            return self.say(problem, cx);
        }
        let account = self
            .cloudflare_account_input
            .read(cx)
            .text()
            .trim()
            .to_string();
        if !account.is_empty()
            && !(account.len() == 32 && account.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return self.say(
                "An account ID is 32 letters and digits, from the account’s home page.",
                cx,
            );
        }
        if Self::an_id_not_a_token(&token, &[&account]) {
            return self.say(
                "That’s the account ID, not the API token: copy the token, then press the button.",
                cx,
            );
        }
        let replacing = self.has_secret(CLOUDFLARE_TOKEN);
        let had_account = self.has_secret(CLOUDFLARE_ACCOUNT);
        let note = "From the Cloudflare integration: deploys to the company’s account.";
        let token_set = if replacing {
            // Who may use it stays as it is.
            SetSecret {
                value: Some(token.clone()),
                ..SetSecret::default()
            }
        } else {
            SetSecret {
                value: Some(token.clone()),
                note: Some(note.to_string()),
                agents: Some(SecretFor::Admins),
                only_new: false,
            }
        };
        let account_set = (!account.is_empty()).then(|| SetSecret {
            value: Some(account),
            note: (!had_account).then(|| note.to_string()),
            agents: (!had_account).then_some(SecretFor::Admins),
            only_new: false,
        });
        self.run(
            window,
            cx,
            move |api, workspace| {
                api.set_secret(&workspace, CLOUDFLARE_TOKEN, &token_set)?;
                // The token's saved, whatever becomes of the account.
                let account = match &account_set {
                    Some(set) => api.set_secret(&workspace, CLOUDFLARE_ACCOUNT, set).err(),
                    None => None,
                };
                Ok((api.vault(&workspace)?, account))
            },
            move |chat, (secrets, account), window, cx| {
                chat.vault = Some(secrets);
                Self::forget_clipboard(&token, cx);
                match account {
                    Some(problem) => {
                        chat.problem = Some(format!(
                            "The token’s saved, but not the account ID: {problem}"
                        ))
                    }
                    None => chat
                        .cloudflare_account_input
                        .update(cx, |input, cx| input.set_text("", window, cx)),
                }
                chat.load_sites(true, cx);
            },
        );
    }

    /// Takes the Cloudflare integration's account ID out of the vault, for
    /// a token that reaches only one.
    fn remove_cloudflare_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            window,
            cx,
            |api, workspace| {
                api.remove_secret(&workspace, CLOUDFLARE_ACCOUNT)?;
                api.vault(&workspace)
            },
            |chat, secrets, _, cx| {
                chat.vault = Some(secrets);
                chat.load_sites(true, cx);
            },
        );
    }

    /// Takes the Cloudflare integration's token and account out of the
    /// vault.
    fn remove_cloudflare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let account = self.has_secret(CLOUDFLARE_ACCOUNT);
        self.run(
            window,
            cx,
            move |api, workspace| {
                api.remove_secret(&workspace, CLOUDFLARE_TOKEN)?;
                if account {
                    api.remove_secret(&workspace, CLOUDFLARE_ACCOUNT)?;
                }
                api.vault(&workspace)
            },
            |chat, secrets, _, cx| {
                chat.vault = Some(secrets);
                chat.integration_removing = false;
                chat.load_sites(true, cx);
            },
        );
    }

    pub(super) fn open_integration(
        &mut self,
        integration: Option<Integration>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if integration == Some(Integration::OtherKeys) {
            return self.show(Pane::Vault, window, cx);
        }
        self.integration_open = integration;
        self.integration_removing = false;
        self.problem = None;
        if matches!(
            integration,
            Some(Integration::Gateway(_) | Integration::ProvidedModels)
        ) {
            self.models_form_filled = false;
            self.fill_models_form(window, cx);
        }
        cx.notify();
    }

    // --- Drawing ---

    /// The frame of a pane Integrations leads to, as [`Chat::pane`], with
    /// the way back.
    pub(super) fn pane_in_integrations(
        &self,
        title: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .px(px(20.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().flex().child(
                link_button("back-to-integrations", "← Integrations").on_click(
                    cx.listener(|chat, _, window, cx| chat.show(Pane::Integrations, window, cx)),
                ),
            ))
            .child(heading_text(18.).pt(px(6.)).pb(px(6.)).child(title.into()))
    }

    /// The Integrations page: one integration, if one's open, or the list.
    pub(super) fn render_integrations(&self, cx: &mut Context<Self>) -> AnyElement {
        let pane = match self.integration_open {
            Some(integration) => self.render_integration(integration, cx),
            None => self.render_integration_list(cx),
        };
        pane.children(self.problem_note())
            .id("integrations-pane")
            .min_h_0()
            .overflow_y_scroll()
            .into_any_element()
    }

    fn render_integration_list(&self, cx: &mut Context<Self>) -> Div {
        let manager = self.role.manages_people();
        let added = self.integrations_added();
        let loaded =
            self.web_settings.is_some() || self.models_settings.is_some() || self.vault.is_some();
        let mut pane =
            self.pane("Integrations")
                .child(div().max_w(px(560.)).text_color(rgb(INK_SOFT)).child(
                    "The services your workspace’s agents use, set up once for everyone here: \
                 nobody needs them on their own computer. Keys stay on the server, or in the \
                 vault for tools agents run themselves.",
                ));
        if !loaded {
            return pane.child(div().pt(px(6.)).text_color(rgb(INK_SOFT)).child("One sec…"));
        }
        pane = pane.child(self.render_ai_switches(cx));
        if added.is_empty() {
            pane = pane.child(
                div()
                    .pt(px(10.))
                    .text_color(rgb(INK_SOFT))
                    .child("Nothing’s set up yet."),
            );
        } else {
            pane = pane.child(section_title("Set up")).child(
                div()
                    .w_full()
                    .max_w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children({
                        let mut rows = Vec::new();
                        for &integration in &added {
                            rows.push(self.integration_row(integration, true, cx));
                        }
                        rows
                    }),
            );
        }
        if !manager {
            return pane.child(
                div()
                    .pt(px(12.))
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("Owners and admins set up integrations."),
            );
        }
        let available = self.integrations_available();
        if available.is_empty() {
            return pane;
        }
        let picking = self.integrations_picking || added.is_empty();
        if !picking {
            return pane.child(div().pt(px(14.)).flex().child(
                primary_button("add-integration", "Add an integration").on_click(cx.listener(
                    |chat, _, _, cx| {
                        chat.integrations_picking = true;
                        cx.notify();
                    },
                )),
            ));
        }
        pane.child(section_title("Add an integration")).child(
            div()
                .w_full()
                .max_w(px(560.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children({
                    let mut rows = Vec::new();
                    for &integration in &available {
                        rows.push(self.integration_row(integration, false, cx));
                    }
                    rows
                }),
        )
    }

    /// AI in this workspace: on or off, all at once or each part, for owners
    /// and admins; what's on, for everyone else.
    fn render_ai_switches(&self, cx: &mut Context<Self>) -> Div {
        let manager = self.role.manages_people();
        let ai = self.ai;
        let mut section = div()
            .w_full()
            .max_w(px(560.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(section_title("AI"));
        if self.ai_settings.is_some_and(|settings| settings.server_off) {
            return section.child(div().text_color(rgb(INK_SOFT)).child(
                "Whoever runs this server has turned AI off for every workspace on it: no \
                 agents, and no talking instead of typing.",
            ));
        }
        let state = match (ai.agents, ai.voice) {
            (true, true) => "On: agents, and talking instead of typing.",
            (true, false) => "Agents are on; talking instead of typing is off.",
            (false, true) => "Agents are off; talking instead of typing is on.",
            (false, false) => "Off: no agents, and no talking instead of typing.",
        };
        if !manager {
            return section.child(div().text_color(rgb(INK_SOFT)).child(state));
        }
        section = section
            .child(
                check_row(
                    "ai-all",
                    ai.any(),
                    "AI features",
                    "Everything below. Off, nobody here sees or uses AI.",
                    true,
                )
                .on_click(cx.listener(move |chat, _, window, cx| {
                    let on = !chat.ai.any();
                    chat.set_ai_features(
                        SetAi {
                            agents: Some(on),
                            voice: Some(on),
                        },
                        window,
                        cx,
                    )
                })),
            )
            .child(
                div().pl(px(24.)).flex().flex_col().children([
                    check_row(
                        "ai-agents",
                        ai.agents,
                        "Agents",
                        "Agents people add, and what they use: models, web search, their \
                         tools and the vault.",
                        true,
                    )
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        let on = !chat.ai.agents;
                        chat.set_ai_features(
                            SetAi {
                                agents: Some(on),
                                voice: None,
                            },
                            window,
                            cx,
                        )
                    })),
                    check_row(
                        "ai-voice",
                        ai.voice,
                        "Talking instead of typing",
                        "And voice messages: Whisper writes down what’s said, on each computer.",
                        true,
                    )
                    .on_click(cx.listener(move |chat, _, window, cx| {
                        let on = !chat.ai.voice;
                        chat.set_ai_features(
                            SetAi {
                                agents: None,
                                voice: Some(on),
                            },
                            window,
                            cx,
                        )
                    })),
                ]),
            );
        if !ai.agents {
            section = section.child(
                div()
                    .pt(px(4.))
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child(
                        "With agents off, what they use is out of sight: TinyFish, models and \
                         other keys stay as they were set up, for when they're back.",
                    ),
            );
        }
        section
    }

    /// An integration in the list: what's set up, with how it's doing, or
    /// what can be, with what it's for.
    fn integration_row(
        &self,
        integration: Integration,
        added: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let detail = if added {
            self.integration_status(integration)
        } else {
            integration.about().to_string()
        };
        let balance = added.then(|| self.balance_of(integration)).flatten();
        div()
            .id(ElementId::Name(
                format!("integration-{}", integration.id()).into(),
            ))
            .px(px(12.))
            .py(px(10.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(LINE))
            .bg(rgb(PAPER))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(BLUE_TINT)))
            .on_click(cx.listener(move |chat, _, window, cx| {
                chat.open_integration(Some(integration), window, cx)
            }))
            .child(integration_badge(integration, 32.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(integration.name(self.hosted)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(INK_SOFT))
                                    .child(integration.kind()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(INK_SOFT))
                            .child(detail),
                    )
                    .when_some(balance, |text, balance| {
                        text.child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(if balance.low { CORAL } else { INK }))
                                .child(balance.said.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(BLUE))
                    .child(if added { "Manage" } else { "Set up" }),
            )
    }

    /// One integration: what it's for, how it's doing, how to set it up,
    /// and what agents may do with it.
    fn render_integration(&self, integration: Integration, cx: &mut Context<Self>) -> Div {
        let manager = self.role.manages_people();
        let added = self.integrations_added().contains(&integration);
        let mut pane =
            div()
                .flex_1()
                .min_w_0()
                .px(px(20.))
                .py(px(16.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().flex().child(
                    link_button("integrations-back", "← Integrations").on_click(
                        cx.listener(|chat, _, window, cx| chat.open_integration(None, window, cx)),
                    ),
                ))
                .child(
                    div()
                        .pt(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(integration_badge(integration, 40.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(heading_text(18.).child(integration.name(self.hosted)))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(INK_SOFT))
                                        .child(integration.kind()),
                                ),
                        ),
                )
                .child(div().max_w(px(560.)).pt(px(4.)).child(integration.about()));
        // Models come from one place at a time: what this would take the
        // place of.
        let status = self.integration_status(integration);
        if let Some(replacing) = status.strip_prefix("Not set up. ").filter(|_| !added) {
            pane = pane.child(
                div()
                    .max_w(px(560.))
                    .mt(px(6.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(rgb(BLUE_TINT))
                    .child(replacing.to_string()),
            );
        }
        if added {
            pane = pane.child(section_title("Now")).child(
                div()
                    .max_w(px(560.))
                    .child(self.integration_status(integration)),
            );
            if let Some(balance) = self.balance_of(integration) {
                pane = pane.child(
                    div()
                        .max_w(px(560.))
                        .text_color(rgb(if balance.low { CORAL } else { INK }))
                        .child(balance.said.clone()),
                );
            } else if self.balances_loading
                && manager
                && matches!(integration, Integration::TinyFish | Integration::Gateway(_))
            {
                pane = pane.child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child("Asking what’s left to spend…"),
                );
            }
        }
        pane = match integration {
            Integration::TinyFish => self.render_tinyfish(pane, manager, added, cx),
            Integration::Gateway(gateway) => self.render_gateway(pane, gateway, manager, added, cx),
            Integration::ProvidedModels => self.render_provided_models(pane, manager, added, cx),
            Integration::Cloudflare => self.render_cloudflare(pane, manager, added, cx),
            Integration::OtherKeys => pane,
        };
        if manager && added {
            pane = pane.child(self.remove_integration(integration, cx));
        }
        pane
    }

    fn render_tinyfish(
        &self,
        mut pane: Div,
        manager: bool,
        added: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(web) = &self.web_settings else {
            return pane;
        };
        let chosen = if added {
            WebToolSet {
                search: web.search,
                pages: web.pages,
            }
        } else {
            self.web_draft
        };
        pane = pane
            .child(section_title("What agents can do"))
            .child(
                check_row(
                    "tinyfish-search",
                    chosen.search,
                    "Search the web",
                    "The best results for what they ask, with a snippet of each.",
                    manager,
                )
                .when(manager, |row| {
                    row.on_click(
                        cx.listener(|chat, _, window, cx| chat.toggle_web_tool(true, window, cx)),
                    )
                }),
            )
            .child(
                check_row(
                    "tinyfish-pages",
                    chosen.pages,
                    "Read web pages",
                    "Pages from the conversation, or that a search found, as text.",
                    manager,
                )
                .when(manager, |row| {
                    row.on_click(
                        cx.listener(|chat, _, window, cx| chat.toggle_web_tool(false, window, cx)),
                    )
                }),
            );
        if manager
            && web
                .used_today
                .iter()
                .any(|used| used.searches + used.pages > 0)
        {
            let used = web
                .used_today
                .iter()
                .map(|used| {
                    format!(
                        "{}: {} {}, {} {}",
                        self.name(&used.user_id),
                        used.searches,
                        if used.searches == 1 {
                            "search"
                        } else {
                            "searches"
                        },
                        used.pages,
                        if used.pages == 1 { "page" } else { "pages" }
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ");
            pane = pane
                .child(section_title("Today, by each person’s agents"))
                .child(
                    div()
                        .max_w(px(560.))
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child(used),
                );
        }
        if !manager {
            return pane;
        }
        let whose = if self.hosted {
            "yaklet’s"
        } else {
            "this server’s"
        };
        // Not over the workspace's own key: switching would remove it.
        if web.provided && web.source == WebSource::Off {
            pane = pane.child(section_title("No TinyFish account?")).child(
                div()
                    .max_w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(format!(
                        "Use {whose} key: this workspace may make {} searches and read {} pages \
                         a day with it.",
                        web.provided_daily_searches.unwrap_or_default(),
                        web.provided_daily_pages.unwrap_or_default()
                    ))
                    .child(
                        div().flex().child(
                            primary_button("tinyfish-use-provided", format!("Use {whose} key"))
                                .on_click(cx.listener(|chat, _, window, cx| {
                                    let draft = chat.draft_tools();
                                    chat.set_web(WebSource::Provided, draft, false, window, cx)
                                })),
                        ),
                    ),
            );
        }
        let own = web.source == WebSource::Own;
        let title = if own {
            "Replace the key"
        } else if web.provided {
            "Or use your own TinyFish account"
        } else {
            "Get your key"
        };
        pane.child(section_title(title))
            .child(steps(
                &[
                    (
                        "Sign up or sign in at TinyFish. It’s free: searches and pages cost \
                         nothing within its daily allowance, which everyone using one key shares.",
                        Some(("Open TinyFish", "https://agent.tinyfish.ai")),
                    ),
                    (
                        "Open API Keys, and create a key.",
                        Some(("Open API Keys", "https://agent.tinyfish.ai/api-keys")),
                    ),
                    (
                        "Copy the key, then press the button below. It’s never shown here.",
                        None,
                    ),
                ],
                cx,
            ))
            .child(
                div().pt(px(6.)).flex().child(
                    primary_button(
                        "tinyfish-save-key",
                        if self.busy {
                            "One sec…"
                        } else if own {
                            "Replace with the copied key"
                        } else {
                            "Add with the copied key"
                        },
                    )
                    .on_click(cx.listener(|chat, _, window, cx| {
                        let draft = chat.draft_tools();
                        chat.set_web(WebSource::Own, draft, true, window, cx)
                    })),
                ),
            )
    }

    fn render_gateway(
        &self,
        mut pane: Div,
        gateway: ModelGateway,
        manager: bool,
        added: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        if !manager {
            return pane;
        }
        let copy: Step = (
            "Copy the key, then press the button below. It’s never shown here.",
            None,
        );
        let list: Vec<Step> = match gateway {
            ModelGateway::OpenRouter => vec![
                (
                    "Sign in at OpenRouter, and buy credits: they pay for agents’ models.",
                    Some(("Open Credits", "https://openrouter.ai/settings/credits")),
                ),
                (
                    "Open Keys, and create a key. Give it a credit limit to cap what agents here \
                     can spend.",
                    Some(("Open Keys", "https://openrouter.ai/settings/keys")),
                ),
                copy,
            ],
            ModelGateway::Vercel => vec![
                (
                    "In your Vercel team’s dashboard, open the AI Gateway tab, and add credits: \
                     they pay for agents’ models.",
                    Some(("Open Vercel", "https://vercel.com/dashboard")),
                ),
                (
                    "In AI Gateway, open API Keys, and create a key.",
                    Some((
                        "Open API Keys",
                        "https://vercel.com/d?to=%2F%5Bteam%5D%2F%7E%2Fai%2Fapi-keys",
                    )),
                ),
                copy,
            ],
            ModelGateway::Cloudflare => vec![
                (
                    "In Cloudflare’s dashboard, open AI → AI Gateway, and create a gateway. Its \
                     name is its gateway ID.",
                    Some(("Open Cloudflare", "https://dash.cloudflare.com")),
                ),
                (
                    "Fill in the gateway ID below, and the account ID, from the account’s home \
                     page (⋯ → Copy account ID).",
                    None,
                ),
                (
                    "Create an API token with Workers AI: Read, for that account.",
                    Some((
                        "Open API Tokens",
                        "https://dash.cloudflare.com/profile/api-tokens",
                    )),
                ),
                (
                    "Copy the token, then press the button below. It’s never shown here.",
                    None,
                ),
            ],
        };
        pane = pane
            .child(section_title(if added {
                "Replace the key"
            } else {
                "Get your key"
            }))
            .child(steps(&list, cx));
        if gateway == ModelGateway::Cloudflare {
            pane = pane.child(
                div()
                    .w_full()
                    .max_w(px(440.))
                    .pt(px(4.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label("Account ID"))
                    .child(field(&self.gateway_account_input))
                    .child(label("Gateway ID"))
                    .child(field(&self.gateway_id_input)),
            );
        }
        pane = pane.child(self.models_limit_field());
        let mut buttons = div().pt(px(8.)).flex().items_center().gap(px(16.)).child(
            primary_button(
                "gateway-save-key",
                if self.busy {
                    "One sec…"
                } else if added {
                    "Replace with the copied key"
                } else {
                    "Add with the copied key"
                },
            )
            .on_click(cx.listener(move |chat, _, window, cx| {
                chat.set_models(ModelSource::Own, Some(gateway), true, window, cx)
            })),
        );
        if added {
            buttons = buttons.child(link_button("gateway-save", "Save changes").on_click(
                cx.listener(move |chat, _, window, cx| {
                    chat.set_models(ModelSource::Own, Some(gateway), false, window, cx)
                }),
            ));
        }
        pane.child(buttons)
    }

    fn render_provided_models(
        &self,
        pane: Div,
        manager: bool,
        added: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        if !manager {
            return pane;
        }
        let Some(models) = &self.models_settings else {
            return pane;
        };
        let whose = if self.hosted {
            "yaklet’s"
        } else {
            "this server’s"
        };
        pane.child(section_title(if added { "Limit" } else { "Use them" }))
            .child(div().max_w(px(560.)).child(format!(
                    "No key needed: agents use {whose} {}{}.",
                    models.provided.map(ModelGateway::name).unwrap_or("gateway"),
                    models
                        .server_monthly_tokens
                        .map(|limit| format!(
                            ", up to {} tokens a month for this workspace",
                            tokens(limit)
                        ))
                        .unwrap_or_default()
                )))
            .child(self.models_limit_field())
            .child(
                div().pt(px(8.)).flex().child(
                    primary_button(
                        "provided-models-use",
                        if self.busy {
                            "One sec…"
                        } else if added {
                            "Save changes"
                        } else {
                            "Use them"
                        },
                    )
                    .on_click(cx.listener(|chat, _, window, cx| {
                        chat.set_models(ModelSource::Provided, None, false, window, cx)
                    })),
                ),
            )
    }

    fn models_limit_field(&self) -> impl IntoElement {
        div()
            .w_full()
            .max_w(px(440.))
            .pt(px(4.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(label("Most tokens a month, for the whole workspace"))
            .child(field(&self.models_limit_input))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(INK_SOFT))
                    .child("Empty for no limit of the workspace’s own."),
            )
    }

    fn render_cloudflare(
        &self,
        mut pane: Div,
        manager: bool,
        added: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        if added {
            pane = pane.child(div().flex().child(
                link_button("cloudflare-sites", "See what’s deployed").on_click(
                    cx.listener(|chat, _, window, cx| chat.show(Pane::Sites, window, cx)),
                ),
            ));
        }
        if !manager {
            return pane;
        }
        // Kept from before, for a token that reaches more than one account.
        if self.has_secret(CLOUDFLARE_ACCOUNT) {
            pane = pane.child(
                div()
                    .max_w(px(560.))
                    .pt(px(6.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.))
                    .child(format!(
                        "An account ID is saved, as {CLOUDFLARE_ACCOUNT}, for a token that reaches \
                         more than one account."
                    ))
                    .child(
                        link_button("cloudflare-forget-account", "Remove the account ID").on_click(
                            cx.listener(|chat, _, window, cx| {
                                chat.remove_cloudflare_account(window, cx)
                            }),
                        ),
                    ),
            );
        }
        pane.child(section_title(if added {
            "Replace the token"
        } else {
            "Get your token"
        }))
        .child(steps(
            &[
                (
                    "In Cloudflare’s dashboard, open API Tokens and create a token from the “Edit \
                     Cloudflare Workers” template, for your company’s account.",
                    Some((
                        "Open API Tokens",
                        "https://dash.cloudflare.com/profile/api-tokens",
                    )),
                ),
                (
                    "If the token can reach more than one account, fill in the account ID below, \
                     from the account’s home page (⋯ → Copy account ID).",
                    None,
                ),
                (
                    "Copy the token, then press the button below. It’s never shown here.",
                    None,
                ),
            ],
            cx,
        ))
        .child(
            div()
                .w_full()
                .max_w(px(440.))
                .pt(px(4.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("Account ID (if more than one)"))
                .child(field(&self.cloudflare_account_input)),
        )
        .child(
            div().pt(px(8.)).flex().child(
                primary_button(
                    "cloudflare-save-token",
                    if self.busy {
                        "One sec…"
                    } else if added {
                        "Replace with the copied token"
                    } else {
                        "Add with the copied token"
                    },
                )
                .on_click(cx.listener(|chat, _, window, cx| chat.set_cloudflare(window, cx))),
            ),
        )
        .child(
            div()
                .max_w(px(560.))
                .text_size(px(12.))
                .text_color(rgb(INK_SOFT))
                .child(format!(
                    "It’s kept in the vault as {CLOUDFLARE_TOKEN}, with the account as \
                     {CLOUDFLARE_ACCOUNT}: the names wrangler looks for. Owners’ and admins’ \
                     agents get them; choose others in the Vault."
                )),
        )
    }

    /// Removing a set-up integration, asked first.
    fn remove_integration(&self, integration: Integration, cx: &mut Context<Self>) -> Div {
        let what = match integration {
            Integration::TinyFish => {
                "Agents lose web search, and the workspace’s key is removed \
                from the server."
            }
            Integration::Gateway(_) => {
                "Agents can’t use the workspace’s models, and its key is \
                removed from the server."
            }
            Integration::ProvidedModels => "Agents can’t use the workspace’s models.",
            Integration::Cloudflare => {
                "The token and account are removed from the vault: agents \
                started after this can’t deploy."
            }
            Integration::OtherKeys => "",
        };
        let mut section = div().pt(px(18.)).max_w(px(560.)).flex().flex_col();
        if !self.integration_removing {
            return section.child(
                div().flex().child(
                    link_button("integration-remove", "Remove")
                        .text_color(rgb(CORAL))
                        .on_click(cx.listener(|chat, _, _, cx| {
                            chat.integration_removing = true;
                            cx.notify();
                        })),
                ),
            );
        }
        section = section.child(
            div()
                .px(px(12.))
                .py(px(8.))
                .flex()
                .items_center()
                .gap(px(14.))
                .rounded(px(8.))
                .bg(rgb(CORAL_WASH))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(format!("Remove {}? {what}", integration.name(self.hosted))),
                )
                .child(
                    link_button("integration-remove-yes", "Remove")
                        .text_color(rgb(CORAL))
                        .on_click(cx.listener(move |chat, _, window, cx| {
                            chat.integration_removing = false;
                            match integration {
                                Integration::TinyFish => {
                                    chat.set_web(WebSource::Off, (None, None), false, window, cx)
                                }
                                Integration::Gateway(_) | Integration::ProvidedModels => {
                                    chat.set_models(ModelSource::Off, None, false, window, cx)
                                }
                                Integration::Cloudflare => chat.remove_cloudflare(window, cx),
                                Integration::OtherKeys => {}
                            }
                        })),
                )
                .child(
                    link_button("integration-remove-no", "Cancel").on_click(cx.listener(
                        |chat, _, _, cx| {
                            chat.integration_removing = false;
                            cx.notify();
                        },
                    )),
                ),
        );
        section
    }
}

/// An integration's badge: its letters on its color.
fn integration_badge(integration: Integration, size: f32) -> impl IntoElement {
    let (letters, color) = integration.badge();
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.25))
        .bg(rgb(color))
        .text_color(rgb(PAPER))
        .text_size(px(size * 0.38))
        .font_weight(FontWeight::BOLD)
        .child(letters)
}

/// A checkbox with its title and what it means.
fn check_row(
    id: &'static str,
    on: bool,
    title: &'static str,
    text: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .max_w(px(560.))
        .px(px(10.))
        .py(px(6.))
        .flex()
        .items_start()
        .gap(px(10.))
        .rounded(px(8.))
        .when(enabled, |row| {
            row.cursor_pointer().hover(|style| style.bg(rgb(BLUE_TINT)))
        })
        .child(
            div()
                .mt(px(2.))
                .size(px(15.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(if on { BLUE } else { FIELD }))
                .when(on, |boxed| {
                    boxed
                        .bg(rgb(BLUE))
                        .child(icon("check", 11.).text_color(rgb(PAPER)))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(INK_SOFT))
                        .child(text),
                ),
        )
}

/// Numbered steps, each with a link to where it's done.
fn steps(list: &[Step], cx: &mut Context<Chat>) -> impl IntoElement {
    div()
        .max_w(px(560.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .children(list.iter().enumerate().map(|(n, (text, link))| {
            div()
                .flex()
                .items_start()
                .gap(px(10.))
                .child(
                    div()
                        .size(px(20.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(BLUE_WASH))
                        .text_color(rgb(BLUE_DEEP))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child((n + 1).to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(*text)
                        .when_some(*link, |step, (label, url)| {
                            step.child(
                                div().flex().child(
                                    link_button(
                                        ElementId::Name(format!("step-link-{n}").into()),
                                        format!("{label} ↗"),
                                    )
                                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(url))),
                                ),
                            )
                        }),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_from_the_clipboard_must_look_like_keys() {
        assert!(looks_like_key("tf_abc-123.XYZ"));
        assert!(!looks_like_key(""));
        assert!(!looks_like_key("has space"));
        assert!(!looks_like_key("https://agent.tinyfish.ai/api-keys"));
        assert!(!looks_like_key("tf-ключ"));
    }

    #[test]
    fn an_account_or_gateway_id_isnt_taken_for_a_token() {
        let account = "0123456789abcdef0123456789abcdef";
        assert!(Chat::an_id_not_a_token(account, &[]));
        assert!(Chat::an_id_not_a_token("my-gateway", &["", "my-gateway"]));
        // Cloudflare's tokens are 40 characters, not all hex.
        assert!(!Chat::an_id_not_a_token(
            "Hk3_pretend-token-forty-characters-long1",
            &[account, "my-gateway"]
        ));
        assert!(!Chat::an_id_not_a_token("anything", &[""]));
    }

    #[test]
    fn tokens_read_as_people_say_them() {
        assert_eq!(tokens(900), "900");
        assert_eq!(tokens(340_400), "340k");
        assert_eq!(tokens(1_234_567), "1.2M");
        assert_eq!(tokens(12_000_000), "12M");
    }
}
