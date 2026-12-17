//! Runs the agents a window runs (see `agents.rs`): starts each the first
//! time it's asked something, keeps a session with it for each of its
//! conversations, and writes its answer into the workspace as it works.
//!
//! An answer starts as an empty message of the agent's, working (see
//! `yaklet_protocol::Work`), and grows with [`ClientMsg::Progress`] a few
//! times a second as the agent writes and uses its tools. When the agent
//! asks permission for something, the message says so, and its owner
//! answers with the buttons this app shows under it.
//!
//! Each conversation answers one question at a time; what's asked
//! meanwhile waits its turn. A turn always ends, however the agent does:
//! its answer says how, and the next question gets its turn.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use async_channel::Sender;
use gpui::{Context, EventEmitter, Task};
use serde_json::Value;
use yaklet_protocol::api::MIN_SECRET_CHARS;
use yaklet_protocol::{
    ClientMsg, MAX_AGENT_BODY_CHARS, MAX_AGENT_STEPS, Message, Step, StepStatus, Work, WorkState,
    tidy_work,
};

use crate::acp::{self, Update};
use crate::agents;
use crate::api::Api;

/// How often an answer's progress is sent while it's being written.
const PROGRESS_EVERY: Duration = Duration::from_millis(400);
/// Most sessions one agent keeps open; past this, those used least lately
/// are closed, if it can close them, as each can be a process of its own.
const MAX_SESSIONS: usize = 6;

/// How to run one agent.
#[derive(Clone, PartialEq)]
pub struct Setup {
    pub name: String,
    pub runtime: String,
    pub folder: PathBuf,
    /// What its owner chose for its settings (its model, mode, effort…),
    /// by each setting's id: one left out is the agent's own default.
    pub chosen: Values,
}

/// Values for an agent's settings, by each setting's id.
pub type Values = std::collections::BTreeMap<String, String>;

/// The settings an agent offers, now known: learned from one of its
/// sessions, or by [`AgentHost::find_settings`].
pub struct SettingsKnown {
    pub agent_id: String,
    pub settings: acp::Settings,
}

/// Something to ask an agent.
pub struct Ask {
    pub agent_id: String,
    pub channel_id: String,
    /// Which of its conversations in the channel: a thread, or `None` for a
    /// direct message's own. Its answer goes there.
    pub thread: Option<i64>,
    /// What to tell it first, when the conversation is new to it: who and
    /// where it is.
    pub intro: String,
    pub text: String,
    /// The MCP servers its session has, as ACP's `session/new` takes them:
    /// yaklet's tools for this conversation.
    pub tools: Vec<Value>,
}

impl Ask {
    // Only restrict a turn. A message prefix can never grant access.
    fn private_review(&self) -> bool {
        self.thread.is_none()
            && self
                .text
                .strip_prefix("Private review ")
                .and_then(|s| s.split_once(". "))
                .is_some_and(|(id, _)| id.len() == 8 && id.bytes().all(|c| c.is_ascii_hexdigit()))
    }
}

/// Something its owner should hear about, if they aren't looking.
pub struct HeadsUp {
    pub channel_id: String,
    pub message_id: i64,
    pub title: String,
    pub body: String,
}

/// A conversation: a channel, and a thread in it or `None`.
type Key = (String, Option<i64>);

/// One agent this window runs.
struct Runner {
    setup: Setup,
    agent: Option<Rc<acp::Agent>>,
    /// Counts the times it's been started, so a session of a process that's
    /// gone is never used.
    generation: u64,
    starting: bool,
    /// Asked while it was starting.
    waiting: Vec<Ask>,
    conversations: HashMap<Key, Conversation>,
    /// Whether it can close a session it's done with.
    closes_sessions: bool,
    /// Counts turns, to find the sessions used least lately.
    turns: u64,
    /// The vault's secrets it was started with: each name, and when its
    /// value was set.
    vault: Vault,
    /// What it may use in the vault changed while it was busy or starting:
    /// it starts again, with what's in it now, once it isn't.
    stale: bool,
    /// The settings it offers, as its latest session said.
    settings: Option<acp::Settings>,
    /// What a new session of it starts with, as its latest new session
    /// said: shown as its defaults.
    defaults: Values,
    /// What its latest question was answered with, as the agent said.
    in_use: Values,
    /// Its settings are to be found out once it's started.
    looking: bool,
    _events: Option<Task<()>>,
}

impl Runner {
    fn new(setup: Setup) -> Self {
        Runner {
            setup,
            agent: None,
            generation: 0,
            starting: false,
            waiting: Vec::new(),
            conversations: HashMap::new(),
            closes_sessions: false,
            turns: 0,
            vault: Vault::new(),
            stale: false,
            settings: None,
            defaults: Values::new(),
            in_use: Values::new(),
            looking: false,
            _events: None,
        }
    }

    fn busy(&self) -> bool {
        self.conversations
            .values()
            .any(|conversation| conversation.busy)
    }

    /// Stops its process, so it starts afresh when it's next asked
    /// something.
    fn stop(&mut self) {
        if let Some(agent) = self.agent.take() {
            agent.kill();
        }
        self._events = None;
        self.stale = false;
        for conversation in self.conversations.values_mut() {
            conversation.session = None;
        }
    }

    fn name(&self) -> &str {
        yaklet_protocol::runtime_name(&self.setup.runtime)
    }
}

impl Drop for Runner {
    /// Whatever still holds on to its process, it stops with it.
    fn drop(&mut self) {
        if let Some(agent) = &self.agent {
            agent.kill();
        }
    }
}

#[derive(Default)]
struct Conversation {
    /// Its session, and which of the agent's processes it's in.
    session: Option<(u64, String)>,
    /// Answering something: what's asked meanwhile waits its turn.
    busy: bool,
    queue: VecDeque<Ask>,
    /// The turn it was last used in.
    used: u64,
    /// The settings its session offers, as it last said.
    settings: Option<acp::Settings>,
    /// What its session's settings are set to, if known.
    current: Values,
    /// What they started as: what each goes back to when nothing's chosen
    /// for it, or what's chosen isn't offered.
    started: Values,
}

/// An answer being written.
struct Reply {
    agent_id: String,
    key: Key,
    session: Option<String>,
    client_id: String,
    /// Once the server has it.
    message_id: Option<i64>,
    text: String,
    /// By the agent's id for the tool call.
    steps: Vec<(String, Step)>,
    state: WorkState,
    note: Option<String>,
    /// What it's waiting for permission to do, first asked first: each
    /// request's id, and the question.
    asking: VecDeque<(Value, acp::Asking)>,
    /// Asked to stop before its session had started.
    stopping: bool,
    /// Changed since its progress was last sent.
    dirty: bool,
    /// How it ended has gone to the server, which hasn't said it has it.
    unconfirmed: bool,
    /// What its owner should hear about once the server has it, as a
    /// heads-up needs the message: a title and what to say.
    untold: Option<(String, String)>,
}

impl Reply {
    fn new(ask: &Ask, client_id: String) -> Self {
        Reply {
            agent_id: ask.agent_id.clone(),
            key: (ask.channel_id.clone(), ask.thread),
            session: None,
            client_id,
            message_id: None,
            text: String::new(),
            steps: Vec::new(),
            state: WorkState::Working,
            note: None,
            asking: VecDeque::new(),
            stopping: false,
            dirty: false,
            unconfirmed: false,
            untold: None,
        }
    }

    /// How its work is going, with the vault's values in `hidden` hidden
    /// before anything's cut short.
    fn work(&self, hidden: &[(String, String)]) -> Work {
        let skip = self.steps.len().saturating_sub(MAX_AGENT_STEPS);
        tidy_work(&Work {
            state: self.state,
            steps: self.steps[skip..]
                .iter()
                .map(|(_, step)| Step {
                    title: redact(&step.title, hidden),
                    status: step.status,
                })
                .collect(),
            asking: self
                .asking
                .front()
                .map(|(_, asking)| redact(&asking.title, hidden)),
            note: self.note.as_deref().map(|note| redact(note, hidden)),
        })
    }

    /// Its text as it can be sent: the vault's values in `hidden` hidden,
    /// what could be the start of one held back while it's still being
    /// written, and cut short if it's too long for one message.
    fn body(&self, hidden: &[(String, String)]) -> String {
        let mut text = redact(&self.text, hidden);
        if self.state == WorkState::Working {
            text.truncate(held_back(&text, hidden));
        }
        if text.chars().count() <= MAX_AGENT_BODY_CHARS {
            return text.trim().to_string();
        }
        let cut: String = text.chars().take(MAX_AGENT_BODY_CHARS - 60).collect();
        format!(
            "{}\n\n… (cut short: too long for one message)",
            cut.trim_end()
        )
    }

    /// The message that starts it, empty and working.
    fn start(&self, hidden: &[(String, String)]) -> ClientMsg {
        ClientMsg::Send {
            channel_id: self.key.0.clone(),
            body: String::new(),
            image_ids: Vec::new(),
            file_ids: Vec::new(),
            client_id: Some(self.client_id.clone()),
            parent_id: self.key.1,
            agent_id: Some(self.agent_id.clone()),
            work: Some(self.work(hidden)),
        }
    }

    /// Ends it, as `state` with `note`: whatever it was doing has ended
    /// with it.
    fn end(&mut self, state: WorkState, note: Option<String>) {
        self.state = state;
        self.note = note;
        for (_, step) in &mut self.steps {
            if step.status == StepStatus::Running {
                step.status = if state == WorkState::Done {
                    StepStatus::Done
                } else {
                    StepStatus::Failed
                };
            }
        }
        self.dirty = true;
    }
}

pub struct AgentHost {
    outgoing: Sender<ClientMsg>,
    /// For the vault's secrets, as an agent starts.
    api: Api,
    workspace: String,
    /// Whether the connection is up and the server knows what this window
    /// runs: until then, what agents write waits.
    online: bool,
    runners: HashMap<String, Runner>,
    replies: Vec<Reply>,
    sent: u64,
    flushing: bool,
    /// Threads where an agent has said only its owner can ask it things.
    declined: HashSet<(String, String, i64)>,
    /// The client ids of those sayings, so the server refusing one says
    /// nothing.
    declines: HashSet<String>,
    /// Every value from the vault an agent's been given in this window,
    /// longest first, by its secret's name: never posted, even once the
    /// secret's changed or gone.
    hidden: Vec<(String, String)>,
    /// What each agent run here may use in the vault, as it last said.
    vault: HashMap<String, Vault>,
    /// The agents whose models are being found out.
    finding: HashSet<String>,
    /// Why finding an agent's models didn't work, the last time.
    find_problems: HashMap<String, String>,
    /// Why an agent's last answer failed, as it said, for its owner's eyes
    /// on this computer only, until it answers again.
    problems: HashMap<String, String>,
}

/// What a session's settings are set to, and, for a new one, what they
/// started as.
struct SessionSettings {
    settings: Option<acp::Settings>,
    current: Values,
    started: Values,
}

/// Most settings set before one question, as a change to one can bring
/// others.
const MAX_SETTINGS_SET: usize = 32;

/// Longest an agent is waited for as it starts.
const START_WAIT: Duration = Duration::from_secs(90);
/// Longest an agent is waited for to start a session to say its settings,
/// or to change one of a session's.
const SETTING_WAIT: Duration = Duration::from_secs(45);

/// What `asked` answers, unless it takes longer than `wait`.
async fn within<T>(
    cx: &gpui::AsyncApp,
    wait: Duration,
    asked: impl std::future::Future<Output = Result<T, acp::Failure>>,
) -> Result<T, acp::Failure> {
    let late = cx.background_executor().timer(wait);
    match futures_util::future::select(std::pin::pin!(asked), std::pin::pin!(late)).await {
        futures_util::future::Either::Left((answer, _)) => answer,
        futures_util::future::Either::Right(_) => {
            Err(acp::Failure::local("It took too long to answer."))
        }
    }
}

/// What an agent may use in the vault: each secret's name, and when its
/// value was set, by name.
pub type Vault = Vec<(String, i64)>;

impl EventEmitter<HeadsUp> for AgentHost {}
impl EventEmitter<SettingsKnown> for AgentHost {}

impl AgentHost {
    pub fn new(outgoing: Sender<ClientMsg>, api: Api, workspace: String) -> Self {
        Self {
            outgoing,
            api,
            workspace,
            online: false,
            runners: HashMap::new(),
            replies: Vec::new(),
            sent: 0,
            flushing: false,
            declined: HashSet::new(),
            declines: HashSet::new(),
            hidden: Vec::new(),
            vault: HashMap::new(),
            finding: HashSet::new(),
            find_problems: HashMap::new(),
            problems: HashMap::new(),
        }
    }

    /// The settings `agent_id` offers, if they're known.
    pub fn settings(&self, agent_id: &str) -> Option<&acp::Settings> {
        self.runners.get(agent_id)?.settings.as_ref()
    }

    /// What one of its settings is unless told otherwise, if known.
    pub fn default_of(&self, agent_id: &str, choice: &str) -> Option<String> {
        self.runners.get(agent_id)?.defaults.get(choice).cloned()
    }

    /// What one of its settings was when it last answered, as it said.
    pub fn in_use(&self, agent_id: &str, choice: &str) -> Option<String> {
        self.runners.get(agent_id)?.in_use.get(choice).cloned()
    }

    /// Whether its settings are being found out.
    pub fn finding_settings(&self, agent_id: &str) -> bool {
        self.finding.contains(agent_id)
    }

    /// Why finding its settings didn't work, the last time, if it didn't.
    pub fn find_problem(&self, agent_id: &str) -> Option<&str> {
        self.find_problems.get(agent_id).map(String::as_str)
    }

    /// Why its last answer failed, as it said, if it did: shown only on
    /// this computer, as it can be about its files.
    pub fn last_problem(&self, agent_id: &str) -> Option<&str> {
        self.problems.get(agent_id).map(String::as_str)
    }

    /// Finds out the settings an agent offers (its models, modes and so on),
    /// without asking it anything: it starts (as it would to answer, with
    /// the vault's secrets) and starts a session, which says them, then
    /// closes it. That costs no tokens, as nothing goes to a model.
    pub fn find_settings(&mut self, agent_id: &str, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get_mut(agent_id) else {
            return;
        };
        if let Some(settings) = runner.settings.clone() {
            cx.emit(SettingsKnown {
                agent_id: agent_id.to_string(),
                settings,
            });
            return;
        }
        if !self.finding.insert(agent_id.to_string()) {
            return;
        }
        self.find_problems.remove(agent_id);
        let running = runner.agent.clone().filter(|agent| !agent.stopped());
        match running {
            Some(agent) => self.look_up_settings(agent_id, agent, cx),
            None => {
                runner.looking = true;
                if !runner.starting {
                    self.start(agent_id.to_string(), cx);
                }
            }
        }
        cx.notify();
    }

    /// Has `agent` start a session in its folder, to say which settings it
    /// offers, and closes it.
    fn look_up_settings(&mut self, agent_id: &str, agent: Rc<acp::Agent>, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get(agent_id) else {
            return;
        };
        let (folder, closes) = (runner.setup.folder.clone(), runner.closes_sessions);
        let (runtime, chosen) = (runner.setup.runtime.clone(), runner.setup.chosen.clone());
        let id = agent_id.to_string();
        cx.spawn(async move |this, cx| {
            let found = within(cx, SETTING_WAIT, agent.new_session(&folder, Vec::new())).await;
            // What it starts on unless told otherwise, as its own app would.
            let defaults = match &found {
                Ok((_, Some(settings))) => {
                    own_defaults(&runtime, &folder, Some(settings), &settings.current())
                }
                _ => Values::new(),
            };
            // On the model it'll run on, its owner's or that, so what it
            // offers is that model's: an effort only some models have.
            let found = match found {
                Ok((session, Some(settings))) => {
                    let settings =
                        on_model(&agent, &session, settings, &chosen, &defaults, cx).await;
                    Ok((session, Some(settings)))
                }
                other => other,
            };
            if let Ok((session, _)) = &found
                && closes
            {
                agent.close(session);
            }
            this.update(cx, |host, cx| {
                host.finding.remove(&id);
                match found {
                    Ok((_, Some(settings))) => {
                        if let Some(runner) = host.runners.get_mut(&id) {
                            runner.defaults = with_own_effort(&runtime, &settings, defaults);
                        }
                        host.learned(&id, settings, cx);
                    }
                    Ok((_, None)) => {
                        host.find_problems.insert(
                            id.clone(),
                            "It doesn’t say which models or modes it offers.".to_string(),
                        );
                    }
                    Err(failure) => {
                        eprintln!("finding {id}'s settings: {}", failure.message);
                        let said = redact(&failure.message, &host.hidden);
                        host.find_problems
                            .insert(id.clone(), format!("Its models couldn’t be found: {said}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// An agent says one of its sessions' settings changed, as when it falls
    /// back to another model.
    fn settings_changed(
        &mut self,
        agent_id: &str,
        session: &str,
        settings: acp::Settings,
        cx: &mut Context<Self>,
    ) {
        let Some(runner) = self.runners.get_mut(agent_id) else {
            return;
        };
        let generation = runner.generation;
        let mut settings = settings;
        if let Some(conversation) = runner.conversations.values_mut().find(|conversation| {
            conversation.session.as_ref() == Some(&(generation, session.to_string()))
        }) {
            settings = settings.keeping_older_model(conversation.settings.as_ref());
            conversation.current = settings.current();
            conversation.settings = Some(settings.clone());
        }
        let changed = runner.in_use != settings.current();
        runner.in_use = settings.current();
        let news = self.learned(agent_id, settings.clone(), cx);
        if changed && !news {
            cx.emit(SettingsKnown {
                agent_id: agent_id.to_string(),
                settings,
            });
        }
    }

    /// Knows the settings an agent offers now, and says so if that's news.
    /// Whether it was news: what's offered changed, not only what each is
    /// set to.
    fn learned(&mut self, agent_id: &str, settings: acp::Settings, cx: &mut Context<Self>) -> bool {
        let Some(runner) = self.runners.get_mut(agent_id) else {
            return false;
        };
        let news = runner
            .settings
            .as_ref()
            .is_none_or(|known| known.offered() != settings.offered());
        runner.settings = Some(settings.clone());
        if news {
            cx.emit(SettingsKnown {
                agent_id: agent_id.to_string(),
                settings,
            });
        }
        news
    }

    /// `text` with every value from the vault an agent's been given here
    /// hidden, as `[ITS_NAME]`.
    pub fn redact(&self, text: &str) -> String {
        redact(text, &self.hidden)
    }

    /// The vault's values hidden now, to check text with away from the
    /// window.
    pub fn hidden(&self) -> Hidden {
        Hidden(self.hidden.clone())
    }

    /// Hides these values from now on.
    fn hide(&mut self, secrets: &[(String, String)]) {
        for (name, value) in secrets {
            if !self.hidden.iter().any(|(_, known)| known == value) {
                self.hidden.push((name.clone(), value.clone()));
            }
        }
        self.hidden
            .sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
    }

    /// Runs these agents from now on. Any other stops, and what it was
    /// writing says so.
    pub fn run(&mut self, agents: HashMap<String, Setup>, cx: &mut Context<Self>) {
        let gone: Vec<String> = self
            .runners
            .keys()
            .filter(|id| !agents.contains_key(*id))
            .cloned()
            .collect();
        for id in gone {
            // Dropped, it stops.
            self.runners.remove(&id);
            self.problems.remove(&id);
            for reply in self.replies.iter_mut().filter(|reply| reply.agent_id == id) {
                if reply.state == WorkState::Working {
                    reply.asking.clear();
                    reply.end(
                        WorkState::Stopped,
                        Some("It stopped running on this computer.".to_string()),
                    );
                }
            }
        }
        for (id, setup) in agents {
            match self.runners.get_mut(&id) {
                // A new folder is for its next session.
                Some(runner) => runner.setup = setup,
                None => {
                    self.runners.insert(id, Runner::new(setup));
                }
            }
        }
        self.flush(cx);
    }

    /// The vault changed, and this is what each agent run here may use in
    /// it now. Those whose secrets changed start again with what's in it
    /// now, those working once they've finished.
    pub fn vault_changed(&mut self, vault: HashMap<String, Vault>) {
        for (id, runner) in &mut self.runners {
            let now = vault.get(id).cloned().unwrap_or_default();
            if runner.starting {
                // Settled once it has started (see `started`).
                runner.stale = true;
            } else if runner.agent.is_none() || runner.vault == now {
                continue;
            } else if runner.busy() {
                runner.stale = true;
            } else {
                runner.stop();
            }
        }
        self.vault = vault;
    }

    /// Whether what agents write can be sent: the connection is up, and the
    /// server has been told what this window runs.
    pub fn set_online(&mut self, online: bool, cx: &mut Context<Self>) {
        self.online = online;
        if !online {
            return;
        }
        for reply in &mut self.replies {
            match reply.message_id {
                // Never heard of, or lost as the connection dropped: sent
                // again, which the server answers once.
                None => {
                    let _ = self.outgoing.try_send(reply.start(&self.hidden));
                }
                // The server may have marked it stopped meanwhile, or not
                // heard how it ended: where it is goes again.
                Some(_) => reply.dirty = true,
            }
        }
        self.flush(cx);
    }

    /// Whether `agent_id` has a conversation going in this thread, so a
    /// reply there is for it without naming it.
    pub fn following(&self, agent_id: &str, channel_id: &str, thread: i64) -> bool {
        self.runners.get(agent_id).is_some_and(|runner| {
            runner
                .conversations
                .contains_key(&(channel_id.to_string(), Some(thread)))
        })
    }

    /// Says, once in a thread, that only its owner can ask it things.
    pub fn decline(
        &mut self,
        agent_id: &str,
        channel_id: &str,
        thread: i64,
        owner: &str,
        cx: &mut Context<Self>,
    ) {
        if !self.online
            || !self.runners.contains_key(agent_id)
            || !self
                .declined
                .insert((agent_id.to_string(), channel_id.to_string(), thread))
        {
            return;
        }
        self.sent += 1;
        let client_id = format!("agent-{}-{}", now_ms(), self.sent);
        self.declines.insert(client_id.clone());
        let _ = self.outgoing.try_send(ClientMsg::Send {
            channel_id: channel_id.to_string(),
            body: format!("Only {owner} can ask me things for now."),
            image_ids: Vec::new(),
            file_ids: Vec::new(),
            client_id: Some(client_id),
            parent_id: Some(thread),
            agent_id: Some(agent_id.to_string()),
            work: Some(Work {
                state: WorkState::Done,
                steps: Vec::new(),
                asking: None,
                note: None,
            }),
        });
        cx.notify();
    }

    /// A message of an agent's this window runs: one of its answers, now
    /// that the server has it.
    pub fn heard(&mut self, message: &Message, cx: &mut Context<Self>) {
        let Some(client_id) = &message.client_id else {
            return;
        };
        self.declines.remove(client_id);
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.client_id == *client_id)
        else {
            return;
        };
        reply.message_id = Some(message.id);
        // Something that happened before the server had it.
        if let Some((title, body)) = reply.untold.take() {
            cx.emit(HeadsUp {
                channel_id: reply.key.0.clone(),
                message_id: message.id,
                title,
                body,
            });
        }
        reply.dirty = true;
        self.flush(cx);
    }

    /// The server has an answer as it is now: once it has how it ended,
    /// it's forgotten.
    pub fn edited(&mut self, message: &Message) {
        let ended = message
            .work
            .as_ref()
            .is_some_and(|work| work.state != WorkState::Working);
        self.replies.retain(|reply| {
            !(ended
                && reply.message_id == Some(message.id)
                && reply.unconfirmed
                && !reply.dirty
                && reply.state != WorkState::Working)
        });
    }

    /// The server refused one of an agent's messages, as it can't write
    /// there now: what it was answering stops. Whether it was one of its.
    pub fn refused(&mut self, client_id: &str, cx: &mut Context<Self>) -> bool {
        if self.declines.remove(client_id) {
            return true;
        }
        let Some(ix) = self
            .replies
            .iter()
            .position(|reply| reply.client_id == client_id)
        else {
            return false;
        };
        let reply = self.replies.remove(ix);
        self.abandon(&reply);
        cx.notify();
        true
    }

    /// One of its answers is gone, deleted or where it can't write any more:
    /// it stops writing it.
    pub fn gone(&mut self, message_id: i64, cx: &mut Context<Self>) {
        let Some(ix) = self
            .replies
            .iter()
            .position(|reply| reply.message_id == Some(message_id))
        else {
            return;
        };
        let reply = self.replies.remove(ix);
        self.abandon(&reply);
        cx.notify();
    }

    /// Stops the agent working on an answer that's been let go of; its turn
    /// ends as the agent says it's stopped.
    fn abandon(&self, reply: &Reply) {
        let Some(agent) = self
            .runners
            .get(&reply.agent_id)
            .and_then(|runner| runner.agent.as_ref())
        else {
            return;
        };
        for (id, _) in &reply.asking {
            agent.answer(id.clone(), None);
        }
        if let Some(session) = &reply.session {
            agent.cancel(session);
        }
    }

    /// What one of its answers is waiting for permission to do, with the
    /// settings, if it's waiting.
    pub fn asking(&self, message_id: i64) -> Option<&acp::Asking> {
        self.reply(message_id)?
            .asking
            .front()
            .map(|(_, asking)| asking)
    }

    /// Whether this window is writing that answer still, so can stop it.
    pub fn working_on(&self, message_id: i64) -> bool {
        self.reply(message_id)
            .is_some_and(|reply| reply.state == WorkState::Working)
    }

    /// Answers what an answer is waiting for permission to do.
    pub fn choose(&mut self, message_id: i64, choice: &str, cx: &mut Context<Self>) {
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.message_id == Some(message_id))
        else {
            return;
        };
        let Some((id, _)) = reply.asking.pop_front() else {
            return;
        };
        if let Some(agent) = self
            .runners
            .get(&reply.agent_id)
            .and_then(|runner| runner.agent.as_ref())
        {
            agent.answer(id, Some(choice));
        }
        reply.dirty = true;
        self.flush(cx);
        cx.notify();
    }

    /// Stops an answer being written.
    pub fn stop(&mut self, message_id: i64, cx: &mut Context<Self>) {
        let Some(reply) = self
            .replies
            .iter_mut()
            .find(|reply| reply.message_id == Some(message_id))
        else {
            return;
        };
        if reply.state != WorkState::Working {
            return;
        }
        let agent = self
            .runners
            .get(&reply.agent_id)
            .and_then(|runner| runner.agent.clone());
        match (&reply.session, agent) {
            (Some(session), Some(agent)) => {
                for (id, _) in reply.asking.drain(..) {
                    agent.answer(id, None);
                }
                agent.cancel(session);
            }
            // Not started yet: it won't be.
            _ => reply.stopping = true,
        }
        cx.notify();
    }

    fn reply(&self, message_id: i64) -> Option<&Reply> {
        self.replies
            .iter()
            .find(|reply| reply.message_id == Some(message_id))
    }

    fn reply_mut(&mut self, client_id: &str) -> Option<&mut Reply> {
        self.replies
            .iter_mut()
            .find(|reply| reply.client_id == client_id)
    }

    // --- Asking ---

    /// Answers `ask` now, unless the agent's starting, or its conversation
    /// is answering something else: then it waits its turn.
    pub fn ask(&mut self, ask: Ask, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get_mut(&ask.agent_id) else {
            return;
        };
        // Stopped, even if it's not said so yet: it starts again.
        if runner.agent.as_ref().is_some_and(|agent| agent.stopped()) {
            runner.agent = None;
            runner._events = None;
        }
        let Some(agent) = runner.agent.clone() else {
            let agent_id = ask.agent_id.clone();
            runner.waiting.push(ask);
            if !runner.starting {
                self.start(agent_id, cx);
            }
            return;
        };
        let generation = runner.generation;
        let key: Key = (ask.channel_id.clone(), ask.thread);
        runner.turns += 1;
        let turn = runner.turns;
        let conversation = runner.conversations.entry(key.clone()).or_default();
        if conversation.busy {
            conversation.queue.push_back(ask);
            return;
        }
        conversation.busy = true;
        conversation.used = turn;
        // Keep ordinary DM history intact. The one-shot session neither reads
        // nor replaces it, and has no Yaklet MCP servers or conversation intro.
        let isolated = ask.private_review();
        let close_after = isolated && runner.closes_sessions;
        let session = conversation
            .session
            .clone()
            .filter(|(of, _)| !isolated && *of == generation)
            .map(|(_, session)| session);
        let current = conversation.current.clone();
        let started = conversation.started.clone();
        let folder = runner.setup.folder.clone();
        let runtime = runner.setup.runtime.clone();
        let chosen = runner.setup.chosen.clone();
        // Its own session's, not whichever reported last.
        let known = conversation.settings.clone();
        let tools = if isolated {
            Vec::new()
        } else {
            ask.tools.clone()
        };
        let client_id = self.post(&ask, cx);
        let agent_id = ask.agent_id.clone();
        cx.spawn(async move |this, cx| {
            let (session, fresh, mut settings, mut current, mut started) = match session {
                Some(session) => (session, false, known, current, started),
                None => match agent.new_session(&folder, tools).await {
                    Ok((session, settings)) => {
                        let now = settings
                            .as_ref()
                            .map(acp::Settings::current)
                            .unwrap_or_default();
                        let started = own_defaults(&runtime, &folder, settings.as_ref(), &now);
                        (session, true, settings, now, started)
                    }
                    Err(failure) => {
                        this.update(cx, |host, cx| {
                            host.finish(&client_id, &agent_id, &key, Err(failure), cx)
                        })
                        .ok();
                        return;
                    }
                },
            };
            // Each setting as its owner chose, if it's offered; otherwise as
            // the session started, its default. In the agent's order, as
            // one can change what another offers (a model, its efforts),
            // and any a change brings are set too.
            let mut visited: HashSet<String> = HashSet::new();
            // OpenCode's effort with each model, for an effort not chosen.
            let efforts = if runtime == "opencode" {
                crate::opencode::efforts()
            } else {
                Values::new()
            };
            // What the agent's said just now, rather than lately.
            let mut said_now = fresh;
            let mut not_set: Vec<String> = Vec::new();
            while let Some(setting) = settings.as_ref().and_then(|settings| {
                settings
                    .0
                    .iter()
                    .find(|setting| !visited.contains(&setting.id))
                    .cloned()
            }) {
                visited.insert(setting.id.clone());
                if visited.len() > MAX_SETTINGS_SET {
                    break;
                }
                // One that's only now appeared starts as it is.
                started
                    .entry(setting.id.clone())
                    .or_insert_with(|| setting.current.clone());
                let id = setting.id.clone();
                // The model it's on now, which an effort goes with.
                let model_now = settings
                    .as_ref()
                    .and_then(|all| all.0.iter().find(|setting| setting.is_model()))
                    .and_then(|model| current.get(&model.id))
                    .cloned();
                let Some(target) = chosen
                    .get(&id)
                    .filter(|value| setting.offers(value))
                    .cloned()
                    .or_else(|| {
                        crate::opencode::effort_for(&id, model_now.as_ref(), &efforts)
                            .filter(|value| setting.offers(value))
                    })
                    .or_else(|| started.get(&id).cloned())
                else {
                    continue;
                };
                if current.get(&id) == Some(&target) || !setting.offers(&target) {
                    continue;
                }
                // Stopped meanwhile: no more of this.
                let stopping = this
                    .update(cx, |host, _| {
                        host.reply_mut(&client_id)
                            .is_none_or(|reply| reply.stopping)
                    })
                    .unwrap_or(true);
                if stopping {
                    break;
                }
                match within(
                    cx,
                    SETTING_WAIT,
                    agent.set_setting(&session, &setting, &target),
                )
                .await
                {
                    Ok(Some(now)) => {
                        let now = now.keeping_older_model(settings.as_ref());
                        current = now.current();
                        settings = Some(now);
                        said_now = true;
                    }
                    Ok(None) => {
                        current.insert(id.clone(), target.clone());
                        if let Some(older) = settings
                            .as_mut()
                            .and_then(|settings| settings.0.iter_mut().find(|known| known.id == id))
                        {
                            older.current = target.clone();
                        }
                    }
                    Err(failure) => {
                        eprintln!("setting {id} to {target}: {}", failure.message);
                        let value = setting.name_of(&target).unwrap_or(&target);
                        not_set.push(if setting.is_model() {
                            format!("Couldn’t switch to {value}")
                        } else {
                            format!("Couldn’t set {} to {value}", setting.name)
                        });
                    }
                }
            }
            let go = this
                .update(cx, |host, cx| {
                    let mut changed = None;
                    if let Some(runner) = host.runners.get_mut(&agent_id) {
                        if fresh {
                            runner.defaults = match &settings {
                                Some(settings) => {
                                    with_own_effort(&runtime, settings, started.clone())
                                }
                                None => started.clone(),
                            };
                        }
                        if runner.in_use != current {
                            changed = runner.settings.clone();
                        }
                        runner.in_use = current.clone();
                    }
                    match (said_now, settings.clone()) {
                        (true, Some(settings)) => {
                            // What's in use changed, if not what's offered:
                            // told either way.
                            if !host.learned(&agent_id, settings, cx)
                                && let Some(settings) = changed
                            {
                                cx.emit(SettingsKnown {
                                    agent_id: agent_id.clone(),
                                    settings,
                                });
                            }
                        }
                        // What it uses changed without a new list (as with
                        // `session/set_model`): the window tells everyone.
                        _ => {
                            if let Some(settings) = changed {
                                cx.emit(SettingsKnown {
                                    agent_id: agent_id.clone(),
                                    settings,
                                });
                            }
                        }
                    }
                    // Its answer says so, as its owner chose otherwise.
                    if let Some(reply) = host.reply_mut(&client_id) {
                        for (n, title) in not_set.into_iter().enumerate() {
                            reply.steps.push((
                                format!("choice-{n}"),
                                Step {
                                    title,
                                    status: StepStatus::Failed,
                                },
                            ));
                            reply.dirty = true;
                        }
                    }
                    let set = SessionSettings {
                        settings,
                        current,
                        started,
                    };
                    host.began(
                        &client_id,
                        &agent_id,
                        &key,
                        generation,
                        &session,
                        (!isolated).then_some(set),
                    )
                })
                .unwrap_or(false);
            let result = if go {
                let text = if fresh && !isolated {
                    format!("{}\n\n{}", ask.intro, ask.text)
                } else {
                    ask.text
                };
                let result = agent.prompt(&session, &text).await;
                // What it wrote before it said it's done is heard first.
                let heard = agent.heard_all();
                let late = cx.background_executor().timer(Duration::from_secs(2));
                futures_util::future::select(std::pin::pin!(heard.recv()), std::pin::pin!(late))
                    .await;
                result
            } else {
                Ok("cancelled".to_string())
            };
            if close_after {
                agent.close(&session);
            }
            this.update(cx, |host, cx| {
                host.finish(&client_id, &agent_id, &key, result, cx)
            })
            .ok();
        })
        .detach();
    }

    /// Starts an answer, empty and working, and remembers it: sent now, or
    /// as soon as the server can hear it. Its client id.
    fn post(&mut self, ask: &Ask, cx: &mut Context<Self>) -> String {
        self.sent += 1;
        let client_id = format!("agent-{}-{}", now_ms(), self.sent);
        let reply = Reply::new(ask, client_id.clone());
        if self.online {
            let _ = self.outgoing.try_send(reply.start(&self.hidden));
        }
        self.replies.push(reply);
        cx.notify();
        client_id
    }

    /// Its session is ready: the conversation keeps it, if the process it's
    /// in is still the agent's. Whether to go on, unless it was stopped
    /// meanwhile or isn't wanted any more.
    fn began(
        &mut self,
        client_id: &str,
        agent_id: &str,
        key: &Key,
        generation: u64,
        session: &str,
        set: Option<SessionSettings>,
    ) -> bool {
        if let Some(set) = set
            && let Some(runner) = self.runners.get_mut(agent_id)
            && runner.generation == generation
            && runner.agent.is_some()
            && let Some(conversation) = runner.conversations.get_mut(key)
        {
            conversation.session = Some((generation, session.to_string()));
            conversation.settings = set.settings;
            conversation.current = set.current;
            conversation.started = set.started;
        }
        let Some(reply) = self.reply_mut(client_id) else {
            return false;
        };
        reply.session = Some(session.to_string());
        !reply.stopping
    }

    /// The agent's done with a question, one way or another: its answer, if
    /// it still has one, says how, and the conversation's next question
    /// gets its turn.
    fn finish(
        &mut self,
        client_id: &str,
        agent_id: &str,
        key: &Key,
        result: Result<String, acp::Failure>,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .runners
            .get(agent_id)
            .map_or("It".to_string(), |runner| runner.name().to_string());
        match &result {
            Err(failure) if !failure.is_local() && failure.code != acp::AUTH_REQUIRED => {
                let said: String = redact(&failure.message, &self.hidden)
                    .chars()
                    .take(MOST_PROBLEM_CHARS)
                    .collect();
                self.problems.insert(agent_id.to_string(), said);
            }
            // Stopped, or not signed in: what it said last is no longer why.
            Err(_) => {
                self.problems.remove(agent_id);
            }
            // Stopped by its owner, perhaps before it was asked: no answer.
            Ok(why) if why == "cancelled" => {}
            Ok(_) => {
                self.problems.remove(agent_id);
            }
        }
        if let Some(reply) = self.reply_mut(client_id) {
            let (state, note) = match result {
                Ok(why) => match why.as_str() {
                    "cancelled" => (WorkState::Stopped, None),
                    "refusal" => (
                        WorkState::Failed,
                        Some("It declined to do that.".to_string()),
                    ),
                    "max_tokens" | "max_turn_requests" => (
                        WorkState::Done,
                        Some("It stopped there: it reached its limit for one answer.".to_string()),
                    ),
                    _ => (WorkState::Done, None),
                },
                Err(failure) => (WorkState::Failed, Some(failure_note(&name, &failure))),
            };
            reply.asking.clear();
            reply.end(state, note);
            let body = match state {
                WorkState::Done => first_line(&reply.text).unwrap_or("Done.").to_string(),
                WorkState::Stopped => "Stopped.".to_string(),
                _ => reply.note.clone().unwrap_or_default(),
            };
            let title = self.runner_title(agent_id);
            self.tell(client_id, title, body, cx);
            self.flush(cx);
        }
        // Its turn's over, however it went.
        let Some(runner) = self.runners.get_mut(agent_id) else {
            return;
        };
        let next = runner.conversations.get_mut(key).and_then(|conversation| {
            conversation.busy = false;
            conversation.queue.pop_front()
        });
        // The vault changed while it worked: it starts again, as it can.
        if runner.stale && !runner.busy() && next.is_none() {
            runner.stop();
        }
        close_old_sessions(runner);
        if let Some(next) = next {
            self.ask(next, cx);
        }
        cx.notify();
    }

    /// Tells its owner about an answer: now, if the server has it, or as
    /// soon as it does.
    fn tell(&mut self, client_id: &str, title: String, body: String, cx: &mut Context<Self>) {
        let body = redact(&body, &self.hidden);
        let Some(reply) = self.reply_mut(client_id) else {
            return;
        };
        match reply.message_id {
            Some(message_id) => {
                let channel_id = reply.key.0.clone();
                cx.emit(HeadsUp {
                    channel_id,
                    message_id,
                    title,
                    body,
                });
            }
            None => reply.untold = Some((title, body)),
        }
    }

    fn runner_title(&self, agent_id: &str) -> String {
        self.runners
            .get(agent_id)
            .map(|runner| runner.setup.name.clone())
            .unwrap_or_default()
    }

    // --- Starting an agent ---

    fn start(&mut self, agent_id: String, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get_mut(&agent_id) else {
            return;
        };
        runner.starting = true;
        // It gets what's in the vault now.
        runner.stale = false;
        let setup = runner.setup.clone();
        let (api, workspace, id) = (self.api.clone(), self.workspace.clone(), agent_id.clone());
        cx.spawn(async move |this, cx| {
            let folder = setup.folder.clone();
            let runtime = setup.runtime.clone();
            let started = cx
                .background_executor()
                .spawn(async move {
                    std::fs::create_dir_all(&folder).map_err(|error| {
                        eprintln!("agent's folder {}: {error}", folder.display());
                        "its folder can’t be made".to_string()
                    })?;
                    let (program, args) = agents::command(&runtime)?;
                    // The vault's secrets it may use, as environment
                    // variables. Without a vault, it starts without them.
                    let given = match api.secrets_for(&workspace, &id) {
                        Ok(given) => given.secrets,
                        Err(problem) => {
                            eprintln!("the vault's secrets for {id}: {problem}");
                            Vec::new()
                        }
                    };
                    let mut vault: Vault = given
                        .iter()
                        .map(|secret| (secret.name.clone(), secret.set_at_ms))
                        .collect();
                    vault.sort();
                    let secrets: Vec<(String, String)> = given
                        .into_iter()
                        .map(|secret| (secret.name, secret.value))
                        .collect();
                    let agent = acp::Agent::start(
                        &program,
                        &args,
                        &folder,
                        &agents::path_variable(),
                        &secrets,
                    )
                    .map_err(|error| {
                        eprintln!("starting {}: {error}", program.display());
                        "it wouldn’t start".to_string()
                    })?;
                    Ok::<_, String>((agent, secrets, vault))
                })
                .await;
            let started = match started {
                Ok((agent, secrets, vault)) => {
                    let agent = Rc::new(agent);
                    match within(cx, START_WAIT, agent.initialize()).await {
                        Ok(hello) => Ok((agent, hello, secrets, vault)),
                        Err(failure) => {
                            agent.kill();
                            eprintln!("starting {agent_id}: {}", failure.message);
                            // What it said stays here, with what it was given
                            // hidden, as it never got to hide them itself.
                            Err((
                                "it didn’t start properly".to_string(),
                                Some(redact(&failure.message, &secrets)),
                            ))
                        }
                    }
                }
                Err(problem) => Err((problem, None)),
            };
            this.update(cx, |host, cx| host.started(&agent_id, started, cx))
                .ok();
        })
        .detach();
    }

    fn started(&mut self, agent_id: &str, started: Started, cx: &mut Context<Self>) {
        let Some(runner) = self.runners.get_mut(agent_id) else {
            // Not run here any more: it stops.
            if let Ok((agent, ..)) = started {
                agent.kill();
            }
            return;
        };
        runner.starting = false;
        let waiting = std::mem::take(&mut runner.waiting);
        match started {
            Ok((agent, hello, secrets, vault)) => {
                // The vault changed as it started: it starts again once
                // it's answered what's waiting, if what it may use did.
                runner.stale =
                    runner.stale && self.vault.get(agent_id).is_none_or(|now| *now != vault);
                runner.vault = vault;
                let events = agent.events.clone();
                let id = agent_id.to_string();
                runner._events = Some(cx.spawn(async move |this, cx| {
                    while let Ok(event) = events.recv().await {
                        if this
                            .update(cx, |host, cx| host.on_event(&id, event, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
                runner.generation += 1;
                runner.closes_sessions =
                    hello["agentCapabilities"]["sessionCapabilities"]["close"].is_object();
                runner.agent = Some(agent.clone());
                let look = std::mem::take(&mut runner.looking);
                // Nothing waiting: it starts again when it's next asked.
                if runner.stale && waiting.is_empty() && !look {
                    runner.stop();
                }
                // What it's given is never posted, by any agent here.
                self.hide(&secrets);
                if look {
                    self.look_up_settings(agent_id, agent, cx);
                }
                for ask in waiting {
                    self.ask(ask, cx);
                }
            }
            Err((problem, said)) => {
                let stop = if problem.ends_with('.') { "" } else { "." };
                let note = format!("Couldn’t start {}: {problem}{stop}", runner.name());
                let looking = std::mem::take(&mut runner.looking);
                let detail = match &said {
                    Some(said) => format!("{note} It said: {said}"),
                    None => note.clone(),
                };
                if looking {
                    self.finding.remove(agent_id);
                    self.find_problems
                        .insert(agent_id.to_string(), detail.clone());
                }
                if let Some(said) = said {
                    self.problems.insert(
                        agent_id.to_string(),
                        said.chars().take(MOST_PROBLEM_CHARS).collect(),
                    );
                }
                for ask in waiting {
                    let client_id = self.post(&ask, cx);
                    if let Some(reply) = self.reply_mut(&client_id) {
                        reply.end(WorkState::Failed, Some(note.clone()));
                    }
                    let title = self.runner_title(agent_id);
                    self.tell(&client_id, title, note.clone(), cx);
                }
                self.flush(cx);
            }
        }
    }

    // --- Hearing from it ---

    fn on_event(&mut self, agent_id: &str, event: acp::Event, cx: &mut Context<Self>) {
        match event {
            acp::Event::Update { session, update } => {
                // It changed a session's model itself, as when it falls
                // back on a rate limit.
                if update["sessionUpdate"] == "config_option_update" {
                    if let Some(settings) = acp::read_settings(&update) {
                        self.settings_changed(agent_id, &session, settings, cx);
                    }
                    return;
                }
                let Some(reply) = self.answering(agent_id, &session) else {
                    return;
                };
                match acp::read_update(&update) {
                    Update::Text(text) => reply.text.push_str(&text),
                    Update::Tool { id, title, status } => {
                        match reply.steps.iter_mut().find(|(known, _)| *known == id) {
                            Some((_, step)) => {
                                if let Some(title) = title {
                                    step.title = title;
                                }
                                if let Some(status) = status {
                                    step.status = status;
                                }
                            }
                            None => reply.steps.push((
                                id,
                                Step {
                                    title: title.unwrap_or_else(|| "Working".to_string()),
                                    status: status.unwrap_or(StepStatus::Running),
                                },
                            )),
                        }
                    }
                    Update::Other => return,
                }
                reply.dirty = true;
                self.flush_soon(cx);
            }
            acp::Event::Permission {
                id,
                session,
                asking,
            } => {
                let agent = self
                    .runners
                    .get(agent_id)
                    .and_then(|runner| runner.agent.clone());
                let title = format!("{} is asking", self.runner_title(agent_id));
                let Some(reply) = self.answering(agent_id, &session) else {
                    if let Some(agent) = agent {
                        agent.answer(id, None);
                    }
                    return;
                };
                let (client_id, body) = (reply.client_id.clone(), asking.title.clone());
                // Asked while it waits on another, it's shown once that's
                // answered.
                reply.asking.push_back((id, asking));
                reply.dirty = true;
                self.tell(&client_id, title, body, cx);
                self.flush(cx);
                cx.notify();
            }
            acp::Event::Heard(heard) => {
                let _ = heard.try_send(());
            }
            acp::Event::Exited(said) => {
                let Some(runner) = self.runners.get_mut(agent_id) else {
                    return;
                };
                // Kept on this computer: what an agent says as it stops can
                // be about its files.
                if !said.is_empty() {
                    eprintln!("{} stopped: {said}", runner.setup.name);
                }
                // Its sessions went with it; what it was answering finishes
                // as its questions fail.
                runner.agent = None;
                runner._events = None;
                // Started again, it gets what's in the vault then.
                runner.stale = false;
                for conversation in runner.conversations.values_mut() {
                    conversation.session = None;
                }
            }
        }
    }

    /// The answer `agent_id` is writing in `session`, if it's writing one.
    fn answering(&mut self, agent_id: &str, session: &str) -> Option<&mut Reply> {
        self.replies.iter_mut().find(|reply| {
            reply.agent_id == agent_id
                && reply.state == WorkState::Working
                && reply.session.as_deref() == Some(session)
        })
    }

    // --- Sending its progress ---

    /// Sends the answers that have changed in a moment, so a burst of
    /// changes goes as one.
    fn flush_soon(&mut self, cx: &mut Context<Self>) {
        if self.flushing {
            return;
        }
        self.flushing = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PROGRESS_EVERY).await;
            this.update(cx, |host, cx| {
                host.flushing = false;
                host.flush(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Sends what's changed of each answer the server has. Those ended are
    /// kept until the server says it has how.
    fn flush(&mut self, _cx: &mut Context<Self>) {
        if !self.online {
            return;
        }
        // Nothing in the vault is posted.
        let hidden = &self.hidden;
        for reply in &mut self.replies {
            let (true, Some(message_id)) = (reply.dirty, reply.message_id) else {
                continue;
            };
            let _ = self.outgoing.try_send(ClientMsg::Progress {
                channel_id: reply.key.0.clone(),
                message_id,
                body: reply.body(hidden),
                work: reply.work(hidden),
            });
            reply.dirty = false;
            reply.unconfirmed = reply.state != WorkState::Working;
        }
    }
}

/// How an agent came to start: it, what it said as it did, and the
/// vault's secrets it was given, and when each was set; or why not.
/// An agent started, or why not: what can be said to everyone, and what it
/// said itself, for its owner on this computer only, if it said anything.
type Started =
    Result<(Rc<acp::Agent>, Value, Vec<(String, String)>, Vault), (String, Option<String>)>;

/// The shortest line of a value written over several lines that's hidden
/// on its own, as a key's lines can be shown without the rest.
const MIN_HIDDEN_LINE: usize = 16;

/// The ways a value can be written out: as it is, on one line, and each
/// line of it that's long enough to give it away.
fn written(value: &str) -> Vec<String> {
    if value.chars().count() < MIN_SECRET_CHARS {
        return Vec::new();
    }
    let mut forms = vec![value.to_string()];
    if value.contains(char::is_whitespace) {
        forms.push(value.split_whitespace().collect::<Vec<_>>().join(" "));
        forms.extend(
            value
                .lines()
                .map(str::trim)
                .filter(|line| line.chars().count() >= MIN_HIDDEN_LINE)
                .map(str::to_string),
        );
    }
    forms
}

/// `text` with each value in `hidden` (longest first) as its secret's
/// name in brackets: an agent can't post what's in the vault.
/// The vault's values, by name, as they were hidden when taken.
#[derive(Clone, Default)]
pub struct Hidden(Vec<(String, String)>);

impl Hidden {
    /// Whether `text` has any of them in it, written any way they're
    /// hidden.
    pub fn found_in(&self, text: &str) -> bool {
        redact(text, &self.0) != text
    }
}

fn redact(text: &str, hidden: &[(String, String)]) -> String {
    let mut text = text.to_string();
    for (name, value) in hidden {
        for form in written(value) {
            if text.contains(&form) {
                text = text.replace(&form, &format!("[{name}]"));
            }
        }
    }
    text
}

/// Where `text` could be ending partway through one of the values in
/// `hidden`: what's from there on waits until more is written, as it's
/// sent as it comes.
fn held_back(text: &str, hidden: &[(String, String)]) -> usize {
    let mut cut = text.len();
    for (_, value) in hidden {
        for form in written(value) {
            let mut from = text.len().saturating_sub(form.len().saturating_sub(1));
            while !text.is_char_boundary(from) {
                from += 1;
            }
            // The longest end of the text that starts the value.
            if let Some((at, _)) = text[from..]
                .char_indices()
                .find(|(at, _)| form.starts_with(&text[from + at..]))
            {
                cut = cut.min(from + at);
            }
        }
    }
    cut
}

/// Whether `phrase` is in `text` as words of their own, not inside others
/// ("rate limit", not "separate limit").
fn has_phrase(text: &str, phrase: &str) -> bool {
    let word = |c: char| c.is_alphanumeric();
    text.match_indices(phrase).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(word)
            && !text[at + phrase.len()..].chars().next().is_some_and(word)
    })
}

/// Most of what an agent said of a problem kept to show its owner.
const MOST_PROBLEM_CHARS: usize = 600;

/// What an answer says when the agent couldn't answer: never what it said
/// on its own, which stays on this computer, as it can be about its files,
/// but what kind of problem it was, when that's a common one.
fn failure_note(name: &str, failure: &acp::Failure) -> String {
    if failure.code == acp::AUTH_REQUIRED {
        return format!(
            "{name} isn’t signed in on this computer. Sign in to it there, then ask again."
        );
    }
    eprintln!("{name}: {}", failure.message);
    if failure.is_local() {
        return format!("{name} stopped before it finished.");
    }
    // Its words, but not its paths or links, which could say "billing"
    // or "rate_limit" of a folder.
    let said = failure
        .message
        .to_lowercase()
        .split_whitespace()
        .filter(|word| !word.contains('/') && !word.contains('\\'))
        .collect::<Vec<_>>()
        .join(" ");
    let says = |phrases: &[&str]| phrases.iter().any(|phrase| has_phrase(&said, phrase));
    // A rate limit first: some say how to pay to lift it.
    if says(&[
        "rate limit",
        "rate limited",
        "rate_limit_exceeded",
        "too many requests",
        "overloaded",
    ]) {
        return format!(
            "{name}’s model is busy, or has had too many questions lately. Try again in a \
             little while."
        );
    }
    if says(&[
        "insufficient balance",
        "insufficient credit",
        "insufficient credits",
        "insufficient_quota",
        "out of credits",
        "credit balance",
        "payment required",
        "exceeded your current quota",
    ]) {
        return format!(
            "{name} couldn’t answer: its model is pay as you go, and that account is out of \
             credits. Choose a model your plan covers, or a free one, or add credits, then \
             ask again."
        );
    }
    if says(&[
        "model not found",
        "model_not_found",
        "unknown model",
        "no such model",
        "invalid model",
    ]) {
        return format!("{name}’s model isn’t available. Choose another, then ask again.");
    }
    format!("{name} ran into a problem, and stopped.")
}

/// Closes the sessions an agent's used least lately, past
/// [`MAX_SESSIONS`], if it can: each can be a process of its own.
fn close_old_sessions(runner: &mut Runner) {
    let (Some(agent), true) = (&runner.agent, runner.closes_sessions) else {
        return;
    };
    let mut open: Vec<(u64, Key)> = runner
        .conversations
        .iter()
        .filter(|(_, conversation)| conversation.session.is_some() && !conversation.busy)
        .map(|(key, conversation)| (conversation.used, key.clone()))
        .collect();
    let live = runner
        .conversations
        .values()
        .filter(|conversation| conversation.session.is_some())
        .count();
    if live <= MAX_SESSIONS {
        return;
    }
    open.sort();
    for (_, key) in open.into_iter().take(live - MAX_SESSIONS) {
        if let Some((_, session)) = runner
            .conversations
            .get_mut(&key)
            .and_then(|conversation| conversation.session.take())
        {
            agent.close(&session);
        }
    }
}

/// The first line of `text` with something on it, to say in a notification.
fn first_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

/// What a new session of `runtime` starts on, as it says (`now`), but as
/// the agent's own app would start: OpenCode's ACP mode doesn't choose the
/// model its terminal app does (see `opencode.rs`).
fn own_defaults(
    runtime: &str,
    folder: &std::path::Path,
    settings: Option<&acp::Settings>,
    now: &Values,
) -> Values {
    let mut started = now.clone();
    if runtime == "opencode"
        && let Some(settings) = settings
    {
        started.extend(crate::opencode::starting_model(folder, settings));
    }
    started
}

/// `defaults`, with the effort OpenCode last used with their model, if it
/// offers one: what an agent of `runtime` runs at unless told otherwise.
fn with_own_effort(runtime: &str, settings: &acp::Settings, mut defaults: Values) -> Values {
    if runtime != "opencode" {
        return defaults;
    }
    let model = settings
        .0
        .iter()
        .find(|setting| setting.is_model())
        .and_then(|model| defaults.get(&model.id))
        .cloned();
    let efforts = crate::opencode::efforts();
    for setting in &settings.0 {
        if let Some(effort) = crate::opencode::effort_for(&setting.id, model.as_ref(), &efforts)
            .filter(|effort| setting.offers(effort))
        {
            defaults.insert(setting.id.clone(), effort);
        }
    }
    defaults
}

/// A session just started with `settings`, switched to the model it'll
/// run on, its owner's choice or its default, if that's another: what it
/// offers then. As it was, if it can't be.
async fn on_model(
    agent: &acp::Agent,
    session: &str,
    settings: acp::Settings,
    chosen: &Values,
    defaults: &Values,
    cx: &mut gpui::AsyncApp,
) -> acp::Settings {
    let Some(model) = settings
        .0
        .iter()
        .find(|setting| setting.is_model())
        .cloned()
    else {
        return settings;
    };
    let Some(target) = chosen
        .get(&model.id)
        .filter(|value| model.offers(value))
        .or_else(|| defaults.get(&model.id))
        .filter(|value| **value != model.current && model.offers(value))
        .cloned()
    else {
        return settings;
    };
    match within(
        cx,
        SETTING_WAIT,
        agent.set_setting(session, &model, &target),
    )
    .await
    {
        Ok(Some(now)) => now.keeping_older_model(Some(&settings)),
        _ => settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_review_is_only_a_top_level_dm_with_a_batch_id() {
        let mut ask = Ask {
            agent_id: "a".into(),
            channel_id: "c".into(),
            thread: None,
            intro: String::new(),
            text: "Private review 01ac5678. Check the evidence.".into(),
            tools: Vec::new(),
        };
        assert!(ask.private_review());
        ask.thread = Some(2);
        assert!(!ask.private_review());
        ask.thread = None;
        for text in [
            "Private review notes. Hi",
            "Private review 0000000x. Hi",
            "hello",
        ] {
            ask.text = text.into();
            assert!(!ask.private_review());
        }
    }

    fn reply(text: &str) -> Reply {
        let ask = Ask {
            agent_id: "a".into(),
            channel_id: "c".into(),
            thread: None,
            intro: String::new(),
            text: String::new(),
            tools: Vec::new(),
        };
        let mut reply = Reply::new(&ask, "x".into());
        reply.text = text.into();
        reply.steps = (0..MAX_AGENT_STEPS + 3)
            .map(|n| {
                (
                    format!("t{n}"),
                    Step {
                        title: format!("step {n}"),
                        status: StepStatus::Running,
                    },
                )
            })
            .collect();
        reply
    }

    #[test]
    fn an_answer_too_long_is_cut_short() {
        let long = reply(&"a".repeat(MAX_AGENT_BODY_CHARS + 10));
        let body = long.body(&[]);
        assert!(body.chars().count() <= MAX_AGENT_BODY_CHARS);
        assert!(body.ends_with("(cut short: too long for one message)"));
        assert_eq!(reply("  hi \n").body(&[]), "hi");
    }

    #[test]
    fn only_the_latest_steps_are_sent() {
        let work = reply("").work(&[]);
        assert_eq!(work.steps.len(), MAX_AGENT_STEPS);
        assert_eq!(work.steps[0].title, "step 3");
    }

    #[test]
    fn ending_ends_what_it_was_doing() {
        let mut done = reply("");
        done.end(WorkState::Done, None);
        assert!(
            done.steps
                .iter()
                .all(|(_, step)| step.status == StepStatus::Done)
        );
        let mut stopped = reply("");
        stopped.end(WorkState::Stopped, None);
        assert!(
            stopped
                .steps
                .iter()
                .all(|(_, step)| step.status == StepStatus::Failed)
        );
        assert!(stopped.dirty);
    }

    #[test]
    fn the_first_question_is_shown_first() {
        let mut asking = reply("");
        for title in ["Run `ls`", "Edit notes.md"] {
            asking.asking.push_back((
                Value::from(title),
                acp::Asking {
                    title: title.to_string(),
                    choices: Vec::new(),
                },
            ));
        }
        assert_eq!(asking.work(&[]).asking.as_deref(), Some("Run `ls`"));
    }

    #[test]
    fn failures_say_nothing_of_this_computer() {
        let local = acp::Failure {
            code: 0,
            message: "The agent stopped.".into(),
        };
        assert_eq!(
            failure_note("Codex", &local),
            "Codex stopped before it finished."
        );
        let theirs = acp::Failure {
            code: -32603,
            message: "ENOENT: /Users/ana/secret/project".into(),
        };
        assert!(!failure_note("Codex", &theirs).contains("/Users"));
    }

    #[test]
    fn common_problems_say_what_kind_they_are() {
        let said = |message: &str| {
            failure_note(
                "OpenCode",
                &acp::Failure {
                    code: -32603,
                    message: message.into(),
                },
            )
        };
        assert!(
            said(
                "Internal error: Insufficient balance. This request is pay-as-you-go, billed \
                 to OpenCode Models credits. Top up at https://opencode.ai/console/org_1/billing"
            )
            .contains("out of credits")
        );
        assert!(
            !said("Insufficient balance at https://opencode.ai/console/org_1").contains("org_1")
        );
        assert!(said("429 Too Many Requests").contains("busy"));
        assert!(said("Model not found: openai/gpt-9").contains("isn’t available"));
        // Not a folder's name, nor a word inside another.
        assert_eq!(
            said("ENOENT: /Users/ana/src/billing-api/rate_limit.rs"),
            "OpenCode ran into a problem, and stopped."
        );
        assert_eq!(
            said("Can't stop updating: separate limit reached"),
            "OpenCode ran into a problem, and stopped."
        );
        // A rate limit that says how to pay to lift it is a rate limit.
        assert!(
            said(
                "Rate limit reached for requests. Add a payment method at \
                 https://platform.openai.com/account/billing"
            )
            .contains("busy")
        );
        assert_eq!(said("boom"), "OpenCode ran into a problem, and stopped.");
    }

    fn hidden(secrets: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut host_hidden: Vec<(String, String)> = secrets
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        host_hidden.sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
        host_hidden
    }

    #[test]
    fn secrets_are_hidden_in_what_an_agent_writes() {
        let secrets = hidden(&[("CF_TOKEN", "abc123secret"), ("SHORT", "1")]);
        assert_eq!(
            redact("export CF_TOKEN=abc123secret; deploy 1 site", &secrets),
            "export CF_TOKEN=[CF_TOKEN]; deploy 1 site"
        );
    }

    #[test]
    fn a_secret_inside_another_hides_neither() {
        let secrets = hidden(&[("A_SHORT", "abcdef01"), ("A_LONG", "abcdef01-0123456789")]);
        assert_eq!(redact("abcdef01-0123456789", &secrets), "[A_LONG]");
        assert_eq!(redact("abcdef01 alone", &secrets), "[A_SHORT] alone");
    }

    #[test]
    fn a_key_over_several_lines_is_hidden_however_its_written() {
        let key = "-----BEGIN KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nBKcwggSjAgEAAoIBAQC7VJTUt9Us8cKj\n-----END KEY-----";
        let secrets = hidden(&[("PRIVATE_KEY", key)]);
        assert_eq!(redact(key, &secrets), "[PRIVATE_KEY]");
        // As a step's title: on one line.
        let one_line = key.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            redact(&format!("echo {one_line}"), &secrets),
            "echo [PRIVATE_KEY]"
        );
        // A line of it on its own.
        assert_eq!(
            redact("part: BKcwggSjAgEAAoIBAQC7VJTUt9Us8cKj", &secrets),
            "part: [PRIVATE_KEY]"
        );
    }

    #[test]
    fn the_start_of_a_secret_waits_while_its_written() {
        let secrets = hidden(&[("CF_TOKEN", "test-example")]);
        let mut writing = reply("Your token is test-ex");
        writing.steps.clear();
        assert_eq!(writing.body(&secrets), "Your token is");
        writing.text.push_str("ample, there.");
        assert_eq!(writing.body(&secrets), "Your token is [CF_TOKEN], there.");
        // Ended, nothing waits: it never will be the rest.
        let mut ended = reply("It ends with test-e");
        ended.end(WorkState::Done, None);
        assert_eq!(ended.body(&secrets), "It ends with test-e");
        // Text that merely ends as no secret starts goes as it is.
        assert_eq!(reply("Deployed.").body(&secrets), "Deployed.");
    }

    #[test]
    fn a_secret_is_hidden_before_anything_is_cut_short() {
        let token = "tok_ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let secrets = hidden(&[("API_TOKEN", token)]);
        // Across where a step's title is cut.
        let mut long = reply("");
        long.steps = vec![(
            "t".to_string(),
            Step {
                title: format!("{}Bearer {token}", "x".repeat(290)),
                status: StepStatus::Running,
            },
        )];
        let title = &long.work(&secrets).steps[0].title;
        assert!(!title.contains("tok_ABCDEFGHIJKLM"), "{title}");
        // Across where the text is cut.
        let mut text = reply(&format!("{}{token}", "y".repeat(MAX_AGENT_BODY_CHARS - 70)));
        text.end(WorkState::Done, None);
        assert!(!text.body(&secrets).contains("tok_ABC"));
    }

    #[test]
    fn a_notification_says_the_first_line() {
        assert_eq!(first_line("\n  \nHere it is.\nMore"), Some("Here it is."));
        assert_eq!(first_line(""), None);
    }
}
