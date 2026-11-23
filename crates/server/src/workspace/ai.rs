//! Turning AI off: a workspace's owners and admins can turn off its agents
//! (and everything they use: models, web search, their tools, the vault's
//! secrets) and talking instead of typing, apart or all at once. Whoever
//! runs a server can turn AI off for every workspace on it, with its `AI`
//! setting set to "off".
//!
//! Agents are turned off here: nothing can add one, run one, speak for one,
//! or get it models, web search or secrets. Voice is written down on each
//! person's computer, so their app turns it off as it's told.

use yaklet_protocol::AiFeatures;
use yaklet_protocol::api::{AiSettings, SetAi};

use super::*;

/// What's said when something needs agents and they're off.
const AGENTS_OFF: &str = "AI agents are off in this workspace. An owner or admin can turn them on \
                          in Settings.";

impl Workspace {
    /// The workspace's AI features, as `caller` sees them.
    pub(super) fn ai_settings(&self) -> Api<AiSettings> {
        Ok(AiSettings {
            features: self.ai(),
            server_off: self.ai_off_on_server(),
        })
    }

    /// Turns AI features on or off, and tells everyone connected.
    pub(super) fn set_ai(&self, caller: &Identity, body: SetAi) -> Api<AiSettings> {
        if caller.guest || !caller.role.unwrap_or_default().manages_people() {
            return fail(403, "Only owners and admins can turn AI on or off.");
        }
        let turning_on = body.agents == Some(true) || body.voice == Some(true);
        if turning_on && self.ai_off_on_server() {
            return fail(
                409,
                "Whoever runs this server has turned AI off for every workspace on it.",
            );
        }
        let was = self.ai();
        let chosen = self.ai_chosen()?;
        let now = AiFeatures {
            agents: body.agents.unwrap_or(chosen.agents),
            voice: body.voice.unwrap_or(chosen.voice),
        };
        for (key, on) in [("ai_agents", now.agents), ("ai_voice", now.voice)] {
            self.sql.exec(
                "INSERT INTO about (key, value) VALUES (?, ?)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                vec![key.into(), (if on { "on" } else { "off" }).into()],
            )?;
        }
        let features = self.ai();
        if features != was {
            // To everyone, guests too: their apps listen.
            let frame = ServerMsg::Ai { features }.to_json();
            let everyone = self.live(self.state.get_websockets());
            self.trace_sending(&everyone, &frame);
            for (socket, _) in &everyone {
                let _ = socket.send_with_str(&frame);
            }
            if features.agents != was.agents {
                // Agents' web tools go with them, to members, who run agents.
                let frame = ServerMsg::WebTools {
                    tools: self.web_tool_set(),
                }
                .to_json();
                let members = self.member_sockets();
                self.trace_sending(&members, &frame);
                for (socket, _) in &members {
                    let _ = socket.send_with_str(&frame);
                }
            }
            // Running agents stop here, whether or not their apps hear.
            if was.agents && !features.agents {
                self.stop_all_hosting("Agents were turned off in this workspace.");
            }
        }
        self.ai_settings()
    }

    /// Which AI features are on now: what owners and admins chose, unless
    /// the server has AI off.
    pub(super) fn ai(&self) -> AiFeatures {
        if self.ai_off_on_server() {
            return AiFeatures::none();
        }
        self.ai_chosen().unwrap_or_default()
    }

    /// Fails, saying so, unless agents are on.
    pub(super) fn agents_on(&self) -> Api<()> {
        if self.ai().agents {
            Ok(())
        } else {
            fail(409, AGENTS_OFF)
        }
    }

    /// What owners and admins chose: everything on, unless they said.
    fn ai_chosen(&self) -> Api<AiFeatures> {
        #[derive(Deserialize)]
        struct Setting {
            key: String,
            value: String,
        }
        let settings: Vec<Setting> = self
            .sql
            .exec(
                "SELECT key, value FROM about WHERE key IN ('ai_agents', 'ai_voice')",
                None,
            )?
            .to_array()?;
        let on = |key: &str| {
            settings
                .iter()
                .find(|setting| setting.key == key)
                .is_none_or(|setting| setting.value != "off")
        };
        Ok(AiFeatures {
            agents: on("ai_agents"),
            voice: on("ai_voice"),
        })
    }

    /// Whether whoever runs this server turned AI off for every workspace:
    /// its `AI` setting is "off".
    fn ai_off_on_server(&self) -> bool {
        self.env
            .var("AI")
            .ok()
            .is_some_and(|value| value.to_string().trim().eq_ignore_ascii_case("off"))
    }
}
